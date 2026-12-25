//! Dessin 2D éditable, porté par le moteur de CadCraft (`cadcraft-engine`) : commandes à
//! invites comme dans CadCraft (ligne, cercle, rectangle...), accroches, sélection, annuler.
//! Le format natif est celui de CadCraft (DXF ou DWG, lus et écrits par `cadcraft-io`).
//!
//! Convention MakerCraft : un calque = un contour à usiner ; les parcours visent des calques.

use std::path::Path;

pub use cadcraft_doc as doc;
pub use cadcraft_engine as engine;
pub use cadcraft_geom as cgeom;
pub use cadcraft_io::dwg_worker;
pub use cadcraft_render as render;

use makercraft_langue::{t, tf};
use cadcraft_engine::Session;
use makercraft_geom::{Bounds2, Vec2};

use crate::Path2;

/// Pages proposées à l'export PDF : nom, petit et grand côté (mm).
pub const PAGES: &[(&str, f64, f64)] = &[("A4", 210.0, 297.0), ("A3", 297.0, 420.0), ("A2", 420.0, 594.0)];

/// Calque du dessin, vu par MakerCraft.
#[derive(Debug, Clone, PartialEq)]
pub struct LayerInfo {
    pub name: String,
    pub rgb: [u8; 3],
    pub visible: bool,
    /// Calque verrouillé : ses objets ne se modifient pas.
    pub locked: bool,
    /// Nombre d'objets sur le calque.
    pub objects: usize,
}

/// Le dessin et sa session d'édition.
pub struct Sketch {
    pub session: Session,
}

impl Default for Sketch {
    fn default() -> Self {
        Self::new()
    }
}

impl Sketch {
    /// Dessin vide en millimètres, avec un premier calque de contour courant.
    pub fn new() -> Self {
        let mut session = Session::empty();
        session.new_drawing(true);
        let mut s = Self { session };
        s.add_layer(t!("Contour 1"));
        s.set_current_layer(t!("Contour 1"));
        s
    }

    /// Lit un DXF ou un DWG (le nom donne le format).
    pub fn from_bytes(bytes: &[u8], name: &str) -> Result<Self, String> {
        let d = cadcraft_io::read(bytes, name).map_err(|e| e.to_string())?;
        let mut session = Session::empty();
        session.open_drawing(d, name, None);
        Ok(Self { session })
    }

    pub fn open(path: &Path) -> Result<Self, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{} : {e}", path.display()))?;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        Self::from_bytes(&bytes, &name)
    }

    /// Écrit le dessin au format donné par `name` (`.dxf` ou `.dwg`).
    pub fn to_bytes(&self, name: &str) -> Result<Vec<u8>, String> {
        let d = self.session.doc().map_err(|e| e.to_string())?;
        cadcraft_io::write(d, name).map_err(|e| e.to_string())
    }

    /// Le dessin en PDF vectoriel, et la phrase qui dit comment il a été mis en page : à l'échelle
    /// 1 sur A4 ou A3 s'il y tient (gabarit à coller sur la matière), sinon réduit sur A4.
    pub fn to_pdf(&self, title: &str) -> Result<(Vec<u8>, String), String> {
        self.to_pdf_on(title, None, None)
    }

    /// Le dessin en PDF sur la page `page` (« A4 », « A3 »... : la plus petite qui convient sinon),
    /// à l'échelle `echelle` (1 si ça tient, sinon réduit).
    pub fn to_pdf_on(&self, title: &str, page: Option<&str>, echelle: Option<f64>) -> Result<(Vec<u8>, String), String> {
        const MARGIN: f64 = 10.0;
        let d = self.session.doc().map_err(|e| e.to_string())?;
        let b = self.display(0.05).bounds;
        let (w, h) = (b.max.x - b.min.x, b.max.y - b.min.y);
        if !(w.is_finite() && h.is_finite()) || w < 0.0 || h < 0.0 || self.objects() == 0 {
            return Err(t!("le dessin est vide").to_owned());
        }
        let landscape = w > h;
        let fits = |short: f64, long: f64| w.min(h) <= short - 2.0 * MARGIN && w.max(h) <= long - 2.0 * MARGIN;
        let k = echelle.unwrap_or(1.0);
        if !(k > 0.0 && k.is_finite()) {
            return Err(t!("échelle positive attendue").to_owned());
        }
        let tient = |s: &f64, l: &f64| fits((s - 2.0 * MARGIN) / k + 2.0 * MARGIN, (l - 2.0 * MARGIN) / k + 2.0 * MARGIN);
        let real = PAGES.iter().filter(|(n, ..)| page.is_none_or(|p| p == *n)).find(|(_, s, l)| tient(s, l)).map(|(n, ..)| *n);
        if let (None, Some(k)) = (real, echelle) {
            let ou = page.unwrap_or(t!("une page A2"));
            return Err(tf!("à l'échelle {k}, le dessin ({w:.0} x {h:.0} mm) ne tient pas sur {ou}"));
        }
        let o = cadcraft_io::pdf::PdfOptions {
            paper: Some(real.or(page).unwrap_or("A4").to_owned()),
            landscape: Some(landscape),
            fit: Some(real.is_none()),
            scale: real.map(|_| k),
            center: Some(true),
            margins: Some([MARGIN; 4]),
            compress: true,
            title: title.to_owned(),
            ..cadcraft_io::pdf::PdfOptions::default()
        };
        let bytes = cadcraft_io::pdf::pdf(en_pouces(d).as_ref().unwrap_or(d), &doc::Space::Model, &o).map_err(|e| e.to_string())?;
        Ok((bytes, real.map_or_else(|| tf!("réduit pour tenir sur une page {}", page.unwrap_or("A4")), |n| tf!("échelle {k} sur {n}"))))
    }

    /// Millimètres par unité du dessin, d'après le fichier ; `None` s'il ne le dit pas.
    pub fn mm_par_unite(&self) -> Option<f64> {
        match self.drawing()?.header.i64("INSUNITS", 0) {
            1 => Some(25.4),
            2 => Some(304.8),
            4 => Some(1.0),
            5 => Some(10.0),
            6 => Some(1000.0),
            _ => None,
        }
    }

    /// Met tout le dessin à l'échelle `k` autour de l'origine puis le déplace de `d` (mm).
    pub fn poser(&mut self, k: f64, d: Vec2) -> Result<(), String> {
        if !(k > 0.0 && k.is_finite() && d.is_finite()) {
            return Err(t!("échelle ou position invalide").into());
        }
        let m = cgeom::Mat3::translate(cgeom::Vec2::new(d.x, d.y)).then_before(cgeom::Mat3::scale(k, k));
        let doc = self.session.doc_mut().map_err(|e| e.to_string())?;
        for h in doc.model.handles() {
            doc.model.modify(h, |e| e.kind.transform(&m));
        }
        Ok(())
    }

    /// Ne garde que les objets des calques `noms`.
    pub fn garder(&mut self, noms: &[String]) -> Result<(), String> {
        let doc = self.session.doc_mut().map_err(|e| e.to_string())?;
        let hors: Vec<doc::Handle> = doc.model.iter().filter(|e| !noms.contains(&e.common.layer)).map(|e| e.handle).collect();
        for h in hors {
            doc.model.remove(h);
        }
        Ok(())
    }

    /// Blocs éclatés en objets simples (blocs imbriqués compris) : un autre dessin n'a pas leurs
    /// définitions.
    pub fn eclater_blocs(&mut self) {
        for _ in 0..8 {
            let blocs: Vec<String> = self
                .drawing()
                .map(|d| d.model.iter().filter(|e| matches!(e.kind, doc::EntityKind::Insert(_))).map(|e| e.handle.hex()).collect())
                .unwrap_or_default();
            if blocs.is_empty() || self.session.execute("explode", &makercraft_ext_api::json!({ "handles": blocs })).is_err() {
                return;
            }
        }
    }

    /// Ajoute les objets de `autre`, en une seule étape d'annulation. Un calque qui existe déjà
    /// ici reçoit un autre nom. Renvoie les objets posés.
    pub fn absorber(&mut self, autre: &Self, label: &str) -> Result<Vec<doc::Handle>, String> {
        let src = autre.drawing().ok_or(t!("pas de dessin"))?;
        let mut noms: Vec<(String, String)> = Vec::new();
        for e in src.model.iter() {
            if !noms.iter().any(|(a, _)| *a == e.common.layer) {
                let voulu = if e.common.layer == "0" { t!("Import") } else { &e.common.layer };
                noms.push((e.common.layer.clone(), self.free_layer_name(voulu)));
            }
        }
        let selection = self.session.selection();
        let common = self.session.current_common();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let snap = cadcraft_engine::Snapshot { label: label.into(), doc: st.doc.clone(), selection };
        for (_, n) in &noms {
            self.add_layer(n);
        }
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let d = std::sync::Arc::make_mut(&mut st.doc);
        let mut out = Vec::new();
        for e in src.model.iter() {
            let layer = noms.iter().find(|(a, _)| *a == e.common.layer).map_or_else(|| e.common.layer.clone(), |(_, b)| b.clone());
            out.push(d.add(&doc::Space::Model, doc::Common { layer, ..common.clone() }, e.kind.clone()).map_err(|e| e.to_string())?);
        }
        st.push_undo(snap);
        st.revision += 1;
        Ok(out)
    }

    /// Retire des objets en une seule étape d'annulation.
    pub fn retirer(&mut self, label: &str, hs: &[doc::Handle]) -> Result<(), String> {
        let selection = self.session.selection();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let snap = cadcraft_engine::Snapshot { label: label.into(), doc: st.doc.clone(), selection };
        let d = std::sync::Arc::make_mut(&mut st.doc);
        for h in hs {
            d.model.remove(*h);
        }
        st.push_undo(snap);
        st.revision += 1;
        self.session.set_selection(Vec::new());
        Ok(())
    }

    /// Nettoie des polylignes (t278) : sommets confondus retirés, celles qui n'ont plus de
    /// longueur supprimées. Renvoie le nombre de sommets et d'objets retirés.
    pub fn nettoyer(&mut self, hs: &[doc::Handle]) -> Result<usize, String> {
        let mut n = 0;
        let mut vides = Vec::new();
        self.edit_entities(t!("Nettoyer"), hs, |k| {
            if let doc::EntityKind::LwPolyline(p) = k {
                let avant = p.vertices.len();
                let proche = |a: &cgeom::PolyVertex, b: &cgeom::PolyVertex| (a.p.x - b.p.x).hypot(a.p.y - b.p.y) < 1e-4;
                p.vertices.dedup_by(|b, a| {
                    let meme = proche(a, b);
                    if meme {
                        a.bulge = b.bulge; // l'arc qui part du point gardé
                    }
                    meme
                });
                if p.closed && p.vertices.len() > 2 && p.vertices.first().zip(p.vertices.last()).is_some_and(|(a, b)| proche(a, b)) {
                    p.vertices.pop();
                }
                n += avant - p.vertices.len();
            }
        })?;
        if let Some(d) = self.drawing() {
            vides = hs
                .iter()
                .copied()
                .filter(|h| {
                    d.model.get(*h).is_some_and(|e| match &e.kind {
                        doc::EntityKind::LwPolyline(p) => p.vertices.len() < 2,
                        doc::EntityKind::Line(l) => (l.a.x - l.b.x).hypot(l.a.y - l.b.y) < 1e-4,
                        _ => false,
                    })
                })
                .collect();
        }
        if !vides.is_empty() {
            n += vides.len();
            self.retirer(t!("Nettoyer"), &vides)?;
        }
        Ok(n)
    }

    /// Objet d'un calque qui passe au plus près de `p` (à moins de `max` mm).
    pub fn objet_pres(&self, layer: &str, p: Vec2, max: f64) -> Option<doc::Handle> {
        let distance = |h: doc::Handle| {
            self.paths_of(h, 0.05)
                .iter()
                .flat_map(|t| {
                    let ferme = t.closed.then(|| t.points.last().copied().zip(t.points.first().copied())).flatten();
                    t.points.windows(2).map(|w| (w[0], w[1])).chain(ferme).collect::<Vec<_>>()
                })
                .map(|(a, b)| {
                    let d = b - a;
                    let k = if d.length() < 1e-12 { 0.0 } else { ((p - a).dot(d) / d.dot(d)).clamp(0.0, 1.0) };
                    (p - (a + d * k)).length()
                })
                .fold(f64::INFINITY, f64::min)
        };
        self.objects_on(layer).into_iter().map(|h| (h, distance(h))).filter(|(_, d)| *d <= max).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(h, _)| h)
    }

    pub(crate) fn drawing(&self) -> Option<&doc::Drawing> {
        self.session.doc().ok()
    }

    /// Nombre d'objets du dessin.
    pub fn objects(&self) -> usize {
        self.drawing().map_or(0, |d| d.model.len())
    }

    /// Le dessin a changé depuis la dernière ouverture ou le dernier enregistrement.
    pub fn revision(&self) -> u64 {
        self.session.state().map_or(0, |s| s.revision)
    }

    pub fn layers(&self) -> Vec<LayerInfo> {
        let Some(d) = self.drawing() else { return Vec::new() };
        d.layers
            .iter()
            .map(|l| {
                let c = l.color.resolve(l.color, l.color);
                LayerInfo {
                    name: l.name.clone(),
                    rgb: [c.0, c.1, c.2],
                    visible: l.on && !l.frozen,
                    locked: l.locked,
                    objects: d.model.iter().filter(|e| e.common.layer == l.name).count(),
                }
            })
            .collect()
    }

    /// Les objets de `hs` modifiables : ni sur un calque verrouillé, ni sur un calque caché.
    pub fn editable(&self, hs: &[doc::Handle]) -> Vec<doc::Handle> {
        let Some(d) = self.drawing() else { return Vec::new() };
        let ok = |name: &str| d.layers.iter().find(|l| l.name == name).is_none_or(|l| l.on && !l.frozen && !l.locked);
        d.model.iter().filter(|e| hs.contains(&e.handle) && ok(&e.common.layer)).map(|e| e.handle).collect()
    }

    /// Objets du calque `layer`.
    pub fn objects_on(&self, layer: &str) -> Vec<doc::Handle> {
        self.drawing().map(|d| d.model.iter().filter(|e| e.common.layer == layer).map(|e| e.handle).collect()).unwrap_or_default()
    }

    /// Calque de l'objet `h`.
    pub fn layer_of(&self, h: doc::Handle) -> Option<String> {
        self.drawing()?.model.iter().find(|e| e.handle == h).map(|e| e.common.layer.clone())
    }

    /// Étire les objets `hs` de `sx` en X et `sy` en Y depuis `base` (mm), en une seule étape
    /// d'annulation. Échelle non uniforme : un cercle devient une ellipse, un arc un arc
    /// d'ellipse, les arcs des polylignes des segments fins (0,01 mm). Facteurs positifs.
    pub fn stretch(&mut self, hs: &[doc::Handle], base: cgeom::Vec2, sx: f64, sy: f64) -> Result<(), String> {
        // un facteur nul aplatit : permis pour des traits seulement, sur un seul axe
        let flat = sx.max(sy) > 0.0 && sx.min(sy) >= 0.0 && hs.iter().all(|h| self.is_line(*h));
        if !((sx > 0.0 && sy > 0.0 || flat) && sx.is_finite() && sy.is_finite()) {
            return Err(t!("facteurs d'échelle invalides").to_owned());
        }
        // les coins arrondis ou chanfreinés gardent leur cote (t384)
        let coins: Vec<_> = hs
            .iter()
            .filter_map(|h| Some((*h, self.coins_de(*h)?.etiree(|p| cgeom::Vec2::new(base.x + (p.x - base.x) * sx, base.y + (p.y - base.y) * sy))?)))
            .collect();
        let selection = self.session.selection();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let snap = cadcraft_engine::Snapshot { label: t!("Étirer").into(), doc: st.doc.clone(), selection };
        let m = cgeom::Mat3::translate(base)
            .then_before(cgeom::Mat3::scale(sx, sy))
            .then_before(cgeom::Mat3::translate(cgeom::Vec2::new(-base.x, -base.y)));
        let d = std::sync::Arc::make_mut(&mut st.doc);
        for h in hs {
            d.model.modify(*h, |e| match (&mut e.kind, coins.iter().find(|c| c.0 == *h)) {
                (doc::EntityKind::LwPolyline(p), Some((_, v))) => p.vertices.clone_from(v),
                (k, _) => stretch_kind(k, &m, sx, sy),
            });
        }
        st.push_undo(snap);
        st.revision += 1;
        Ok(())
    }

    /// Pose une polyligne fermée (forme de `crate::shapes`) sur le contour courant, par la
    /// commande `pline` de CadCraft (annulable) ; renvoie son identifiant.
    pub fn add_closed_polyline(&mut self, v: &[crate::shapes::Vertex]) -> Result<Option<doc::Handle>, String> {
        let vs: Vec<makercraft_ext_api::Value> = v.iter().map(|p| makercraft_ext_api::json!({ "p": [p.x, p.y], "bulge": p.bulge })).collect();
        let before: Vec<doc::Handle> = self.drawing().map(|d| d.model.handles()).unwrap_or_default();
        self.session.execute("pline", &makercraft_ext_api::json!({ "vertices": vs, "closed": true })).map_err(|e| e.to_string())?;
        Ok(self.drawing().and_then(|d| d.model.handles().into_iter().find(|h| !before.contains(h))))
    }

    /// Pose des tracés (texte, panneaux) sur le calque `layer`, créé au besoin et rendu courant,
    /// en une seule étape d'annulation. Renvoie leurs identifiants.
    pub fn add_strokes(&mut self, label: &str, layer: &str, strokes: &[crate::text::Stroke]) -> Result<Vec<doc::Handle>, String> {
        let selection = self.session.selection();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let snap = cadcraft_engine::Snapshot { label: label.into(), doc: st.doc.clone(), selection };
        self.set_current_layer(layer);
        let common = self.session.current_common();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let d = std::sync::Arc::make_mut(&mut st.doc);
        let mut out = Vec::with_capacity(strokes.len());
        for s in strokes {
            let vertices = s.points.iter().map(|p| cgeom::PolyVertex::new(cgeom::Vec2::new(p.x, p.y))).collect();
            let kind = doc::EntityKind::LwPolyline(doc::LwPolyline { vertices, closed: s.closed, const_width: 0.0, elevation: 0.0, plinegen: false });
            out.push(d.add(&doc::Space::Model, common.clone(), kind).map_err(|e| e.to_string())?);
        }
        st.push_undo(snap);
        st.revision += 1;
        Ok(out)
    }

    /// Nom de calque libre tiré de `wish` (caractères interdits retirés, numéro ajouté au besoin).
    pub fn free_layer_name(&self, wish: &str) -> String {
        let clean: String = wish.chars().map(|c| if c.is_control() || "<>/\\\":;?*|=`,".contains(c) { ' ' } else { c }).take(40).collect();
        let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
        let clean = if clean.is_empty() { t!("Contour").to_owned() } else { clean };
        let names: Vec<String> = self.layers().into_iter().map(|l| l.name.to_lowercase()).collect();
        let free = |n: &String| !names.contains(&n.to_lowercase());
        std::iter::once(clean.clone()).chain((2..).map(|i| format!("{clean} {i}"))).find(free).unwrap_or(clean)
    }

    /// Modifie des objets en une seule étape d'annulation (`f` sur chaque objet `hs`).
    fn edit_entities(&mut self, label: &str, hs: &[doc::Handle], mut f: impl FnMut(&mut doc::EntityKind)) -> Result<(), String> {
        let selection = self.session.selection();
        let st = self.session.state_mut().map_err(|e| e.to_string())?;
        let snap = cadcraft_engine::Snapshot { label: label.into(), doc: st.doc.clone(), selection };
        let d = std::sync::Arc::make_mut(&mut st.doc);
        for h in hs {
            d.model.modify(*h, |e| f(&mut e.kind));
        }
        st.push_undo(snap);
        st.revision += 1;
        Ok(())
    }

    /// Opération sur le sommet d'une polyligne situé en `at` (édition des nœuds). Un point qui
    /// n'est pas un sommet (milieu d'un segment) reçoit un nouveau sommet avec `VertexOp::Insert`.
    pub fn vertex_op(&mut self, h: doc::Handle, at: cgeom::Vec2, op: VertexOp) -> Result<(), String> {
        let d = self.drawing().ok_or(t!("pas de dessin"))?;
        let e = d.model.get(h).ok_or(t!("objet introuvable"))?;
        let doc::EntityKind::LwPolyline(p) = &e.kind else { return Err(t!("seulement sur une polyligne (Décomposer, puis Joindre)").into()) };
        let near = |q: cgeom::Vec2| (q.x - at.x).hypot(q.y - at.y) < 1e-6;
        let idx = p.vertices.iter().position(|v| near(v.p));
        let (n, closed) = (p.vertices.len(), p.closed);
        // segment dont `at` est le milieu, pour l'insertion
        let seg = (0..if closed { n } else { n.saturating_sub(1) }).find(|&i| {
            let (a, b) = (p.vertices[i].p, p.vertices[(i + 1) % n].p);
            near(cgeom::Vec2::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0))
        });
        match (op, idx, seg) {
            (VertexOp::Delete, Some(i), _) if n > 2 => self.edit_entities(t!("Supprimer le sommet"), &[h], |k| {
                if let doc::EntityKind::LwPolyline(p) = k {
                    p.vertices.remove(i);
                }
            }),
            (VertexOp::Delete, Some(_), _) => Err(t!("une polyligne garde au moins deux sommets").into()),
            (VertexOp::Arc | VertexOp::Straight, Some(i), _) => {
                // tan(90° / 4) : quart de cercle
                let bulge = if op == VertexOp::Arc { (std::f64::consts::FRAC_PI_2 / 4.0).tan() } else { 0.0 };
                self.edit_entities(t!("Segment suivant"), &[h], |k| {
                    if let doc::EntityKind::LwPolyline(p) = k
                        && let Some(v) = p.vertices.get_mut(i)
                    {
                        v.bulge = bulge;
                    }
                })
            }
            (VertexOp::Insert, None, Some(i)) => self.edit_entities(t!("Ajouter un sommet"), &[h], |k| {
                if let doc::EntityKind::LwPolyline(p) = k
                    && let Some(v) = p.vertices.get_mut(i)
                {
                    v.bulge = 0.0;
                    p.vertices.insert(i + 1, cgeom::PolyVertex { p: at, bulge: 0.0, start_width: 0.0, end_width: 0.0 });
                }
            }),
            _ => Err(t!("pas de sommet à cet endroit").into()),
        }
    }

    /// Réparer : ferme les polylignes presque fermées (extrémités à moins de `tol` mm) et
    /// joint les tracés qui se touchent (`join` de CadCraft). Renvoie le nombre de fermetures.
    pub fn repair(&mut self, hs: &[doc::Handle], tol: f64) -> Result<usize, String> {
        let d = self.drawing().ok_or(t!("pas de dessin"))?;
        let to_close: Vec<doc::Handle> = hs
            .iter()
            .copied()
            .filter(|h| {
                d.model.get(*h).is_some_and(|e| match &e.kind {
                    doc::EntityKind::LwPolyline(p) => !p.closed && p.vertices.len() > 2 && p.vertices.first().zip(p.vertices.last()).is_some_and(|(a, b)| (a.p.x - b.p.x).hypot(a.p.y - b.p.y) <= tol),
                    _ => false,
                })
            })
            .collect();
        if !to_close.is_empty() {
            self.edit_entities(t!("Réparer"), &to_close, |k| {
                if let doc::EntityKind::LwPolyline(p) = k {
                    p.vertices.pop();
                    p.closed = true;
                }
            })?;
        }
        let rest: Vec<String> = hs.iter().filter(|h| !to_close.contains(h)).map(|h| h.hex()).collect();
        if rest.len() > 1 {
            // joindre peut ne rien trouver à joindre : ce n'est pas une erreur ici
            let _ = self.session.execute("join", &makercraft_ext_api::json!({ "handles": rest }));
        }
        Ok(to_close.len())
    }

    /// Dégagements d'angle (dogbone ou T-bone) de rayon `r` aux coins saillants des polylignes
    /// fermées `hs` (coins que la fraise ne peut pas atteindre dans une poche ou un trou) : une
    /// encoche en arc de cercle, celle que laisse une fraise de rayon `r` qui touche le coin,
    /// centrée sur la bissectrice (dogbone) ou contre le segment qui arrive (T-bone, l'encoche
    /// entre dans la paroi du segment qui part). Renvoie le nombre de coins traités.
    pub fn relieve_corners(&mut self, hs: &[doc::Handle], r: f64, tbone: bool) -> Result<usize, String> {
        if !(r > 0.0 && r.is_finite()) {
            return Err(t!("rayon de fraise positif attendu").into());
        }
        let mut count = 0;
        self.edit_entities(if tbone { t!("T-bone") } else { t!("Dogbone") }, hs, |k| {
            if let doc::EntityKind::LwPolyline(p) = k
                && p.closed
                && p.vertices.iter().all(|v| v.bulge.abs() < 1e-12)
            {
                let (v, n) = relief_vertices(&p.vertices, r, tbone);
                count += n;
                p.vertices = v;
            }
        })?;
        Ok(count)
    }

    /// Paramètres du réseau associatif `h` (None si ce n'en est pas un).
    pub fn array_of(&self, h: doc::Handle) -> Option<doc::ArrayParams> {
        let d = self.drawing()?;
        d.array_params(d.model.get(h)?)
    }

    /// La forme d'origine d'un réseau est-elle sortie pour modification (ARRAYEDIT Source) ?
    pub fn array_editing(&self) -> bool {
        self.drawing().is_some_and(|d| d.model.iter().any(|e| d.array_params(e).is_some_and(|a| a.editing.is_some())))
    }

    /// Réseaux associatifs du dessin, dans l'ordre de création.
    pub fn arrays(&self) -> Vec<doc::Handle> {
        self.drawing().map(|d| d.model.iter().filter(|e| d.array_params(e).is_some()).map(|e| e.handle).collect()).unwrap_or_default()
    }

    /// Un des objets `hs` est-il un réseau associatif ?
    pub fn has_array(&self, hs: &[doc::Handle]) -> bool {
        self.drawing().is_some_and(|d| d.model.iter().any(|e| hs.contains(&e.handle) && d.array_params(e).is_some()))
    }

    /// Avant une commande de réseau : réseaux toujours associatifs (le lien avec la forme
    /// d'origine reste, le réseau reste modifiable) et posés sur le contour de la forme choisie.
    pub fn prepare_array(&mut self) {
        let sel = self.session.selection();
        if let Some(l) = sel.first().and_then(|h| self.layer_of(*h))
            && l != self.current_layer()
        {
            self.set_current_layer(&l);
        }
        if self.drawing().is_some_and(|d| d.header.i64("ARRAYASSOCIATIVITY", 1) != 1)
            && let Ok(d) = self.session.doc_mut()
        {
            d.header.set_i64("ARRAYASSOCIATIVITY", 1);
        }
    }

    /// Rayon de l'objet `h` s'il s'agit d'un cercle ou d'un arc.
    pub fn is_line(&self, h: doc::Handle) -> bool {
        self.drawing().is_some_and(|d| d.model.iter().any(|e| e.handle == h && matches!(e.kind, doc::EntityKind::Line(_))))
    }

    pub fn radius_of(&self, h: doc::Handle) -> Option<f64> {
        let e = self.drawing()?.model.iter().find(|e| e.handle == h)?;
        match &e.kind {
            doc::EntityKind::Circle(c) => Some(c.radius),
            doc::EntityKind::Arc(a) => Some(a.radius),
            _ => None,
        }
    }

    /// Coins réglables de `h` : rectangle, ou forme fermée à coins arrondis pareils.
    pub fn coins_de(&self, h: doc::Handle) -> Option<crate::coins::Coins> {
        match &self.drawing()?.model.iter().find(|e| e.handle == h)?.kind {
            doc::EntityKind::LwPolyline(p) if p.closed => crate::coins::lire(&p.vertices),
            _ => None,
        }
    }

    /// Refait les coins de `h` (une étape d'annulation).
    pub fn changer_coins(&mut self, h: doc::Handle, t: crate::coins::Taille) -> Result<(), String> {
        let v = self.coins_de(h).ok_or(t!("cette forme n'a pas de coins réglables"))?.sommets(t)?;
        self.edit_entities(t!("Coins"), &[h], |k| {
            if let doc::EntityKind::LwPolyline(p) = k {
                p.vertices.clone_from(&v);
            }
        })
    }

    /// Tire le nœud `q` de `h` jusqu'en `vers`. Un rectangle à coins arrondis ou chanfreinés
    /// change de taille et garde ses coins ; `None` pour toute autre forme.
    pub fn tirer_rectangle(&mut self, h: doc::Handle, q: cgeom::Vec2, vers: cgeom::Vec2) -> Option<Result<(), String>> {
        let c = self.coins_de(h).filter(|c| c.rectangle && c.taille != crate::coins::Taille::Droit)?;
        let Some(v) = c.tiree(q, vers) else { return Some(Err(t!("rectangle trop petit : modification ignorée").to_owned())) };
        Some(self.edit_entities(t!("Étirer"), &[h], |k| {
            if let doc::EntityKind::LwPolyline(p) = k {
                p.vertices.clone_from(&v);
            }
        }))
    }

    /// Centre et rayon exacts de `h`, si c'est un cercle entier.
    pub fn circle_of(&self, h: doc::Handle) -> Option<(Vec2, f64)> {
        match &self.drawing()?.model.iter().find(|e| e.handle == h)?.kind {
            doc::EntityKind::Circle(c) => Some((Vec2::new(c.center.x, c.center.y), c.radius)),
            _ => None,
        }
    }

    pub fn current_layer(&self) -> String {
        self.drawing().map(|d| d.header.str("CLAYER", "0")).unwrap_or_default()
    }

    /// Ajoute un calque s'il n'existe pas ; renvoie vrai s'il a été créé.
    pub fn add_layer(&mut self, name: &str) -> bool {
        match self.session.doc_mut() {
            Ok(d) => {
                let created = d.ensure_layer(name);
                if created {
                    let used: Vec<cadcraft_color::Color> = d.layers.iter().map(|l| l.color).collect();
                    if let Some(l) = d.layers.last_mut() {
                        l.color = new_layer_color(&used);
                    }
                }
                created
            }
            Err(_) => false,
        }
    }

    pub fn set_current_layer(&mut self, name: &str) {
        self.add_layer(name);
        if let Ok(d) = self.session.doc_mut() {
            d.header.set_str("CLAYER", name);
        }
    }

    /// Premier nom libre « Contour n ».
    pub fn next_contour_name(&self) -> String {
        let names: Vec<String> = self.layers().into_iter().map(|l| l.name).collect();
        (1..).map(|i| tf!("Contour {i}")).find(|n| !names.contains(n)).unwrap_or_else(|| t!("Contour").into())
    }

    /// Liste d'affichage de l'espace objet (polylignes et triangles en coordonnées monde).
    pub fn display(&self, tolerance: f64) -> render::DisplayList {
        let Some(d) = self.drawing() else { return render::DisplayList::default() };
        let opts = render::Options { tolerance, ..render::Options::default() };
        render::build(en_pouces(d).as_ref().unwrap_or(d), &doc::Space::Model, &opts)
    }

    /// Tracés d'un calque, en polylignes (arcs et courbes découpés à `tolerance` mm).
    pub fn contours(&self, layer: &str, tolerance: f64) -> Vec<Path2> {
        let Some(d) = self.drawing() else { return Vec::new() };
        let opts = render::Options { tolerance, text: false, linetypes: false, ..render::Options::default() };
        let ents = d.model.iter().filter(|e| e.common.layer == layer).map(|e| e.as_ref());
        let list = render::build_entities(d, ents, &opts);
        let paths: Vec<Path2> = list
            .prims
            .iter()
            .filter(|p| p.kind == render::Kind::Polyline)
            .filter_map(|p| {
                let pts: Vec<Vec2> = list.verts.get(p.start as usize..(p.start + p.len) as usize)?.iter().map(|v| Vec2::new(v.x, v.y)).collect();
                if pts.len() < 2 {
                    return None;
                }
                Some(close_path(layer, pts))
            })
            .collect();
        chain_open(paths, JOIN_TOL)
    }

    /// Tracé d'un objet, s'il n'en donne qu'un (ligne, arc, cercle, polyligne, courbe).
    pub fn path_of(&self, h: doc::Handle, tolerance: f64) -> Option<Path2> {
        let mut v = self.paths_of(h, tolerance);
        if v.len() == 1 { v.pop() } else { None }
    }

    /// Tous les tracés d'un objet (un bloc ou un réseau en donne plusieurs).
    pub(crate) fn paths_of(&self, h: doc::Handle, tolerance: f64) -> Vec<Path2> {
        let Some((d, e)) = self.drawing().and_then(|d| Some((d, d.model.get(h)?))) else { return Vec::new() };
        let opts = render::Options { tolerance, text: false, linetypes: false, ..render::Options::default() };
        let list = render::build_entities(d, std::iter::once(e.as_ref()), &opts);
        list.prims
            .iter()
            .filter(|p| p.kind == render::Kind::Polyline && p.len > 1)
            .filter_map(|p| list.verts.get(p.start as usize..(p.start + p.len) as usize))
            .map(|v| close_path(&e.common.layer, v.iter().map(|v| Vec2::new(v.x, v.y)).collect()))
            .collect()
    }

    /// Tous les tracés usinables, calque par calque (sans les lignes de construction ni les cotes).
    pub fn all_contours(&self, tolerance: f64) -> Vec<Path2> {
        self.layers().iter().filter(|l| !is_reference_layer(&l.name)).flat_map(|l| self.contours(&l.name, tolerance)).collect()
    }

    /// Encombrement du dessin (vide s'il n'y a rien).
    pub fn bounds(&self) -> Bounds2 {
        self.all_contours(0.05).iter().flat_map(|p| p.points.iter().copied()).collect()
    }
}

/// Écart toléré entre deux extrémités qui se touchent (mm).
const JOIN_TOL: f64 = 0.01;

/// Met bout à bout les tracés ouverts dont les extrémités se touchent (à `tol` près) : six
/// lignes et arcs dessinés l'un après l'autre font un seul contour, fermé s'il revient à son
/// départ. Les tracés déjà fermés restent tels quels.
pub(crate) fn chain_open(paths: Vec<Path2>, tol: f64) -> Vec<Path2> {
    // l'ordre du dessin est gardé : un contour prend la place de son premier morceau
    let mut rest: Vec<Option<Path2>> = paths.into_iter().map(Some).collect();
    let mut out = Vec::new();
    let near = |a: Vec2, b: Vec2| (a - b).length() <= tol;
    let ends = |p: &Path2| p.points.first().copied().zip(p.points.last().copied());
    for i in 0..rest.len() {
        let Some(mut cur) = rest[i].take() else { continue };
        if cur.closed {
            out.push(cur);
            continue;
        }
        while let Some((first, last)) = ends(&cur) {
            if cur.points.len() > 2 && near(first, last) {
                break;
            }
            let found = rest.iter().position(|o| {
                o.as_ref().filter(|o| !o.closed).and_then(ends).is_some_and(|(a, b)| near(last, a) || near(last, b) || near(first, a) || near(first, b))
            });
            let Some(mut o) = found.and_then(|j| rest[j].take()).map(|o| o.points) else { break };
            let (Some(&a), Some(&b)) = (o.first(), o.last()) else { break };
            if near(last, a) {
                cur.points.extend(o.drain(1..));
            } else if near(last, b) {
                o.reverse();
                cur.points.extend(o.drain(1..));
            } else {
                if near(first, a) {
                    o.reverse();
                }
                o.pop();
                o.append(&mut cur.points);
                cur.points = o;
            }
        }
        let closed = cur.points.len() > 3 && cur.points.first().zip(cur.points.last()).is_some_and(|(a, b)| near(*a, *b));
        if closed {
            cur.points.pop();
            cur.closed = true;
        }
        out.push(cur);
    }
    out
}

/// Un tracé dont les extrémités se rejoignent est fermé (le dernier point est retiré).
/// Le dessin dont les cotes s'écrivent en pouces, quand l'affichage l'est. C'est une copie pour
/// l'écran ou le papier : le fichier garde des cotes en mm.
fn en_pouces(d: &doc::Drawing) -> Option<doc::Drawing> {
    let cote = |e: &doc::Entity| matches!(e.kind, doc::EntityKind::Dimension(_));
    if !makercraft_langue::unites::pouces() || !d.model.iter().any(|e| cote(e.as_ref())) {
        return None;
    }
    let mut d = d.clone();
    for s in d.dim_styles.iter_mut() {
        s.linear_factor /= makercraft_langue::unites::POUCE;
        s.decimals = s.decimals.max(3);
    }
    Some(d)
}

fn close_path(layer: &str, mut pts: Vec<Vec2>) -> Path2 {
    let closed = pts.len() > 2 && pts.first().zip(pts.last()).is_some_and(|(a, b)| (*a - *b).length() < 1e-6);
    if closed {
        pts.pop();
    }
    Path2 { layer: layer.to_owned(), points: pts, closed }
}

/// Opération sur un sommet de polyligne (édition des nœuds).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VertexOp {
    Delete,
    /// Le segment qui part du sommet devient un arc (quart de cercle), ou une droite.
    Arc,
    Straight,
    /// Nouveau sommet au milieu d'un segment.
    Insert,
}

/// Sommets d'un polygone fermé avec une boucle de dégagement à chaque coin saillant.
pub fn relief_vertices(v: &[cgeom::PolyVertex], r: f64, tbone: bool) -> (Vec<cgeom::PolyVertex>, usize) {
    let n = v.len();
    if n < 3 {
        return (v.to_vec(), 0);
    }
    // orientation : aire signée positive = sens trigonométrique
    let area: f64 = (0..n).map(|i| {
        let (a, b) = (v[i].p, v[(i + 1) % n].p);
        a.x * b.y - b.x * a.y
    }).sum();
    let s = if area >= 0.0 { 1.0 } else { -1.0 };
    let unit = |x: f64, y: f64| {
        let l = x.hypot(y);
        if l > 1e-12 { (x / l, y / l) } else { (0.0, 0.0) }
    };
    // angle orienté de u vers w (radians, -pi..pi)
    let angle = |u: (f64, f64), w: (f64, f64)| (u.0 * w.1 - u.1 * w.0).atan2(u.0 * w.0 + u.1 * w.1);
    let mut out = Vec::with_capacity(n * 2);
    let mut count = 0;
    for i in 0..n {
        let (pp, p, pn) = (v[(i + n - 1) % n].p, v[i].p, v[(i + 1) % n].p);
        let (l1, l2) = ((p.x - pp.x).hypot(p.y - pp.y), (pn.x - p.x).hypot(pn.y - p.y));
        let e1 = unit(p.x - pp.x, p.y - pp.y);
        let e2 = unit(pn.x - p.x, pn.y - p.y);
        let z = e1.0 * e2.1 - e1.1 * e2.0;
        let vertex = |q: cgeom::Vec2, bulge: f64| cgeom::PolyVertex { p: q, bulge, start_width: 0.0, end_width: 0.0 };
        // coin saillant (tourne du côté de l'intérieur), pas un alignement
        if s * z <= 1e-9 {
            out.push(vertex(p, 0.0));
            continue;
        }
        // Centre c du cercle de la fraise qui touche le coin : à r du coin, côté intérieur,
        // sur la bissectrice (dogbone) ou sur la normale intérieure du segment qui arrive
        // (T-bone, le dégagement entre alors dans la paroi du segment qui part). Le tracé suit
        // le segment qui arrive jusqu'au cercle (a), contourne le cercle par l'extérieur, en
        // passant par m, et reprend sur le segment qui part (b).
        let out_dir = unit(e1.0 - e2.0, e1.1 - e2.1);
        let n_in = (-s * e1.1, s * e1.0);
        let d = if tbone { (-n_in.0, -n_in.1) } else { out_dir }; // c = p - r d
        let c = (p.x - r * d.0, p.y - r * d.1);
        let ta = 2.0 * r * (d.0 * e1.0 + d.1 * e1.1);
        let tb = -2.0 * r * (d.0 * e2.0 + d.1 * e2.1);
        if ta < -1e-9 || tb < 1e-9 || ta > 0.5 * l1 + 1e-9 || tb > 0.5 * l2 + 1e-9 {
            out.push(vertex(p, 0.0));
            continue;
        }
        let a = (p.x - ta * e1.0, p.y - ta * e1.1);
        let b = (p.x + tb * e2.0, p.y + tb * e2.1);
        // point le plus à l'extérieur de l'arc : le coin (dogbone) ou le fond du dégagement
        // dans la paroi du segment qui part (T-bone)
        let m = if tbone { (c.0 + r * s * e2.1, c.1 - r * s * e2.0) } else { (p.x, p.y) };
        let rel = |q: (f64, f64)| (q.0 - c.0, q.1 - c.1);
        let theta = angle(rel(a), rel(m)) + angle(rel(m), rel(b));
        out.push(vertex(cgeom::Vec2::new(a.0, a.1), (theta / 4.0).tan()));
        out.push(vertex(cgeom::Vec2::new(b.0, b.1), 0.0));
        count += 1;
    }
    (out, count)
}

/// Calques de repère, jamais usinés : lignes de construction et cotes.
pub const REFERENCE_LAYERS: [&str; 2] = ["Construction", "Cotes"];

pub fn is_reference_layer(name: &str) -> bool {
    REFERENCE_LAYERS.contains(&name)
}

/// Couleur d'un nouveau contour, jamais déjà prise : d'abord des couleurs bien distinctes de la
/// palette AutoCAD (bleu, rouge, vert, magenta, cyan, jaune, orange...), puis des teintes
/// réparties par l'angle d'or, en couleurs vraies.
pub fn new_layer_color(used: &[cadcraft_color::Color]) -> cadcraft_color::Color {
    const ACI: [u8; 14] = [5, 1, 3, 6, 4, 2, 30, 150, 210, 90, 170, 40, 230, 120];
    if let Some(i) = ACI.iter().find(|i| !used.contains(&cadcraft_color::Color::Index(**i))) {
        return cadcraft_color::Color::Index(*i);
    }
    let mut k = used.len() as f64;
    loop {
        let h = (k * 137.508) % 360.0;
        let c = hsv(h, 0.65, 0.95);
        if !used.contains(&c) {
            return c;
        }
        k += 1.0;
    }
}

fn hsv(h: f64, s: f64, v: f64) -> cadcraft_color::Color {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;
    let (r, g, b) = match (h / 60.0) as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let u = |f: f64| ((f + m) * 255.0).round().clamp(0.0, 255.0) as u8;
    cadcraft_color::Color::True(cadcraft_color::Rgb(u(r), u(g), u(b)))
}

/// Échelle non uniforme d'un objet (`m` : la même transformation en matrice).
fn stretch_kind(kind: &mut doc::EntityKind, m: &cgeom::Mat3, sx: f64, sy: f64) {
    use std::f64::consts::{FRAC_PI_2, TAU};
    let uniform = (sx - sy).abs() <= 1e-12 * sx.max(sy);
    match kind {
        doc::EntityKind::Circle(c) if !uniform => {
            let ctr = m.apply(c.center.xy());
            let (ax, ay) = (c.radius * sx, c.radius * sy);
            let major = if ax >= ay { cgeom::Vec3::new(ax, 0.0, 0.0) } else { cgeom::Vec3::new(0.0, ay, 0.0) };
            *kind = doc::EntityKind::Ellipse(doc::Ellipse { center: cgeom::Vec3::new(ctr.x, ctr.y, c.center.z), major, ratio: ax.min(ay) / ax.max(ay), start: 0.0, end: TAU });
        }
        doc::EntityKind::Arc(a) if !uniform => {
            let ctr = m.apply(a.center.xy());
            let (ax, ay) = (a.radius * sx, a.radius * sy);
            // paramètre de l'ellipse : compté depuis le grand axe
            let (major, shift) = if ax >= ay { (cgeom::Vec3::new(ax, 0.0, 0.0), 0.0) } else { (cgeom::Vec3::new(0.0, ay, 0.0), FRAC_PI_2) };
            *kind = doc::EntityKind::Ellipse(doc::Ellipse {
                center: cgeom::Vec3::new(ctr.x, ctr.y, a.center.z),
                major,
                ratio: ax.min(ay) / ax.max(ay),
                start: a.start - shift,
                end: a.end - shift,
            });
        }
        doc::EntityKind::LwPolyline(p) if !uniform && p.vertices.iter().any(|v| v.bulge.abs() > 1e-12) => {
            let pts = flatten_bulges(&p.vertices, p.closed, 0.01);
            p.vertices = pts.into_iter().map(|q| cgeom::PolyVertex { p: m.apply(q), bulge: 0.0, start_width: 0.0, end_width: 0.0 }).collect();
        }
        k => k.transform(m),
    }
}

/// Sommets d'une polyligne à arcs (renflements) remplacés par des segments à `tol` près.
pub fn flatten_bulges(v: &[cgeom::PolyVertex], closed: bool, tol: f64) -> Vec<cgeom::Vec2> {
    let n = v.len();
    let mut out = Vec::with_capacity(n * 4);
    let count = if closed { n } else { n.saturating_sub(1) };
    if let Some(first) = v.first() {
        out.push(first.p);
    }
    for i in 0..count {
        let (Some(a), Some(b)) = (v.get(i), v.get((i + 1) % n.max(1))) else { continue };
        let last = closed && i + 1 == n;
        let b2 = a.bulge;
        if b2.abs() > 1e-12 {
            let (dx, dy) = (b.p.x - a.p.x, b.p.y - a.p.y);
            let d = (dx * dx + dy * dy).sqrt();
            if d > 1e-12 {
                let theta = 4.0 * b2.atan();
                let r = d * (1.0 + b2 * b2) / (4.0 * b2.abs());
                // centre : à gauche de la corde pour un renflement positif (sens trigonométrique)
                let k = (1.0 - b2 * b2) / (4.0 * b2);
                let (cx, cy) = (a.p.x + dx / 2.0 - dy * k, a.p.y + dy / 2.0 + dx * k);
                let a0 = (a.p.y - cy).atan2(a.p.x - cx);
                let step = if r > tol { 2.0 * (1.0 - tol / r).acos() } else { theta.abs() };
                let segs = ((theta.abs() / step.max(1e-3)).ceil() as usize).clamp(2, 720);
                for s in 1..segs {
                    let t = a0 + theta * s as f64 / segs as f64;
                    out.push(cgeom::Vec2::new(cx + r * t.cos(), cy + r * t.sin()));
                }
            }
        }
        if !last {
            out.push(b.p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn strokes_come_and_go_in_one_step() {
        let mut s = Sketch::new();
        let name = s.free_layer_name("Texte : Zoé");
        assert_eq!(name, "Texte Zoé");
        let t = |x: f64, closed| crate::text::Stroke { points: vec![Vec2::new(x, 0.0), Vec2::new(x + 5.0, 0.0), Vec2::new(x, 5.0)], closed };
        let hs = s.add_strokes("Texte", &name, &[t(0.0, true), t(10.0, false)]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!((hs.len(), s.current_layer()), (2, name.clone()));
        let c = s.contours(&name, 0.01);
        assert_eq!(c.iter().map(|p| p.closed).collect::<Vec<_>>(), [true, false]);
        assert_eq!(s.free_layer_name("texte zoé"), "texte zoé 2");
        assert!(s.session.undo().is_ok());
        assert_eq!(s.objects(), 0);
    }

    #[test]
    fn dogbone_on_each_corner_of_a_square() {
        use super::cgeom::{PolyVertex, Vec2};
        let sq: Vec<PolyVertex> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
            .iter()
            .map(|&(x, y)| PolyVertex { p: Vec2::new(x, y), bulge: 0.0, start_width: 0.0, end_width: 0.0 })
            .collect();
        let near = |q: Vec2, x: f64, y: f64| (q.x - x).abs() < 1e-9 && (q.y - y).abs() < 1e-9;
        let k = 1.5 * 2f64.sqrt();
        let (v, n) = super::relief_vertices(&sq, 1.5, false);
        assert_eq!(n, 4);
        assert_eq!(v.len(), 8);
        // coin (10, 0) : le tracé quitte le bas à 1,5 x racine(2) du coin, passe par le coin
        // en demi-cercle (fraise de rayon 1,5 centrée à l'intérieur) et reprend sur le côté droit
        assert!(near(v[2].p, 10.0 - k, 0.0) && (v[2].bulge - 1.0).abs() < 1e-9);
        assert!(near(v[3].p, 10.0, k) && v[3].bulge == 0.0);
        // T-bone au coin (10, 0) : fraise centrée en (10, 1,5), tangente au bas, le dégagement
        // entre de 1,5 mm dans la paroi droite (x = 11,5) et reprend en (10, 3)
        let (t, n) = super::relief_vertices(&sq, 1.5, true);
        assert_eq!(n, 4);
        assert!(near(t[2].p, 10.0, 0.0) && (t[2].bulge - 1.0).abs() < 1e-9);
        assert!(near(t[3].p, 10.0, 3.0));
        // carré parcouru dans l'autre sens : mêmes points, arcs dans l'autre sens
        let rev: Vec<PolyVertex> = sq.iter().rev().cloned().collect();
        let (w, n) = super::relief_vertices(&rev, 1.5, false);
        assert_eq!(n, 4);
        assert!(w.iter().all(|x| x.bulge == 0.0 || (x.bulge + 1.0).abs() < 1e-9));
    }

    #[test]
    fn layer_colors_never_repeat() {
        let mut used = Vec::new();
        for _ in 0..60 {
            let c = super::new_layer_color(&used);
            assert!(!used.contains(&c));
            used.push(c);
        }
    }

    /// Étoile et oblong posés par `pline` : tracés fermés du contour courant.
    #[test]
    fn star_and_oblong_are_closed_contours() {
        let mut sk = Sketch::new();
        let layer = sk.current_layer();
        let Ok(star) = crate::shapes::star(5, 25.0, 10.0, (50.0, 50.0), 0.0) else { panic!("étoile") };
        let Ok(oblong) = crate::shapes::oblong(60.0, 20.0, true, (0.0, 0.0), 0.0) else { panic!("oblong") };
        for v in [star, oblong] {
            match sk.add_closed_polyline(&v) {
                Ok(Some(_)) => {}
                other => panic!("pose : {other:?}"),
            }
        }
        let c = sk.contours(&layer, 0.01);
        assert_eq!(c.len(), 2);
        assert!(c.iter().all(|p| p.closed));
        // l'oblong a ses demi-cercles : bien plus que 4 points
        assert!(c.iter().any(|p| p.points.len() > 20));
    }

    /// Le lien du réseau (forme d'origine + paramètres) survit à l'enregistrement DXF du .mkc,
    /// et le réseau reste modifiable après relecture.
    #[test]
    fn associative_array_survives_dxf_roundtrip() {
        let mut sk = Sketch::new();
        if let Err(e) = sk.session.execute("circle", &serde_json::json!({ "center": [0.0, 0.0], "radius": 5.0 })) {
            panic!("cercle : {e}");
        }
        let hs: Vec<String> = sk.session.doc().map(|d| d.model.handles()).unwrap_or_default().iter().map(|h| h.hex()).collect();
        assert_eq!(hs.len(), 1);
        let p = serde_json::json!({ "handles": hs, "rows": 2, "cols": 3, "rowSpacing": 20.0, "colSpacing": 20.0 });
        if let Err(e) = sk.session.execute("arrayrect", &p) {
            panic!("réseau : {e}");
        }
        let arrays = |s: &Sketch| -> Vec<(doc::Handle, doc::ArrayParams)> {
            let Ok(d) = s.session.doc() else { return Vec::new() };
            d.model.iter().filter_map(|e| d.array_params(e).map(|a| (e.handle, a))).collect()
        };
        let before = arrays(&sk);
        assert_eq!(before.len(), 1, "le réseau doit être associatif");
        let bytes = match sk.to_bytes("essai.dxf") {
            Ok(b) => b,
            Err(e) => panic!("écriture : {e}"),
        };
        let mut back = match Sketch::from_bytes(&bytes, "essai.dxf") {
            Ok(s) => s,
            Err(e) => panic!("relecture : {e}"),
        };
        let after = arrays(&back);
        assert_eq!(after.len(), 1, "le lien du réseau est perdu à la relecture");
        assert_eq!(after.first().map(|a| &a.1.kind), before.first().map(|a| &a.1.kind));
        // toujours modifiable : 4 colonnes
        let Some((h, _)) = after.first() else { panic!("réseau absent") };
        if let Err(e) = back.session.execute("arrayedit", &serde_json::json!({ "handle": h.hex(), "cols": 4 })) {
            panic!("arrayedit après relecture : {e}");
        }
        let edited = arrays(&back);
        assert_eq!(edited.len(), 1);
        assert_ne!(edited.first().map(|a| &a.1.kind), after.first().map(|a| &a.1.kind), "le réseau n'a pas changé");
        // les copies sont des tracés usinables du contour
        // les 8 exemplaires sont des tracés fermés du contour d'origine, donc usinés
        let all = back.all_contours(0.05);
        assert_eq!(all.len(), 8);
        assert!(all.iter().all(|c| c.closed && c.layer == "Contour 1"));
    }

    #[test]
    fn bulge_semicircle_flattened_on_the_circle() {
        let v = [
            cgeom::PolyVertex { p: cgeom::Vec2::new(0.0, 0.0), bulge: 1.0, start_width: 0.0, end_width: 0.0 },
            cgeom::PolyVertex { p: cgeom::Vec2::new(2.0, 0.0), bulge: 0.0, start_width: 0.0, end_width: 0.0 },
        ];
        let pts = flatten_bulges(&v, false, 0.01);
        assert!(pts.len() > 10);
        for q in &pts {
            let r = ((q.x - 1.0).powi(2) + q.y.powi(2)).sqrt();
            assert!((r - 1.0).abs() < 1e-9, "point hors du cercle : {q:?}");
            assert!(q.y <= 1e-9, "arc positif : sous la corde de gauche à droite");
        }
    }

    use super::*;

    #[test]
    fn only_a_line_can_be_flattened() {
        let mut s = Sketch::new();
        for t in ["line", "10,10", "12,50", "", "rectang", "0,0", "40,20"] {
            if let Err(e) = s.session.cmdline(t) {
                panic!("{t} : {e}");
            }
        }
        let hs = s.objects_on("Contour 1");
        let (line, other): (Vec<_>, Vec<_>) = hs.into_iter().partition(|h| s.is_line(*h));
        assert_eq!((line.len(), other.len()), (1, 1));
        let base = cgeom::Vec2::new(10.0, 10.0);
        assert!(s.stretch(&other, base, 0.0, 1.0).is_err());
        assert!(s.stretch(&line, base, 0.0, 0.0).is_err());
        if let Err(e) = s.stretch(&line, base, 0.0, 1.0) {
            panic!("{e}");
        }
        let c = s.contours("Contour 1", 0.05);
        let l = c.iter().find(|p| !p.closed).unwrap_or_else(|| panic!("{c:?}"));
        assert!(l.points.iter().all(|p| p.x == 10.0) && (l.points[0].y - l.points[1].y).abs() == 40.0, "{l:?}");
    }

    #[test]
    fn six_separate_pieces_make_one_closed_contour() {
        let mut s = Sketch::new();
        // six lignes tracées une à une, deux à l'envers, plus une ligne seule à côté
        let segs = [("0,0", "10,0"), ("15,5", "10,0"), ("15,5", "15,15"), ("15,15", "5,20"), ("0,10", "5,20"), ("0,10", "0,0"), ("30,0", "40,0")];
        for (a, b) in segs {
            for t in ["line", a, b, ""] {
                if let Err(e) = s.session.cmdline(t) {
                    panic!("{t} : {e}");
                }
            }
        }
        let c = s.contours("Contour 1", 0.05);
        assert_eq!(c.len(), 2, "{c:?}");
        let ferme = c.iter().find(|p| p.closed).unwrap_or_else(|| panic!("{c:?}"));
        assert_eq!(ferme.points.len(), 6, "{ferme:?}");
        assert!(c.iter().any(|p| !p.closed && p.points.len() == 2));
    }

    #[test]
    fn new_sketch_has_a_current_contour_layer() {
        let s = Sketch::new();
        assert_eq!(s.current_layer(), "Contour 1");
        assert!(s.layers().iter().any(|l| l.name == "Contour 1"));
        assert_eq!(s.next_contour_name(), "Contour 2");
    }

    #[test]
    fn rectangle_command_gives_a_closed_contour_that_survives_dxf() {
        let mut s = Sketch::new();
        if let Err(e) = s.session.cmdline("rectang") {
            panic!("rectang : {e}");
        }
        for t in ["0,0", "40,20"] {
            if let Err(e) = s.session.cmdline(t) {
                panic!("{t} : {e}");
            }
        }
        let c = s.contours("Contour 1", 0.05);
        assert_eq!(c.len(), 1, "{c:?}");
        assert!(c[0].closed);
        assert_eq!(c[0].points.len(), 4);
        let bytes = match s.to_bytes("essai.dxf") {
            Ok(b) => b,
            Err(e) => panic!("écriture : {e}"),
        };
        let back = match Sketch::from_bytes(&bytes, "essai.dxf") {
            Ok(s) => s,
            Err(e) => panic!("relecture : {e}"),
        };
        assert_eq!(back.contours("Contour 1", 0.05).len(), 1);
    }
}
