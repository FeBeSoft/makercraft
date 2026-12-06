//! Assistant de réception d'un outil (atelier Outils, t172 et t175), dans la fenêtre standard
//! des assistants (`makercraft-assistant-ui`).
//!
//! Déroulé arrêté avec Manu le 06/12/2026 :
//! 1. Type d'outil : nature (achat, cotes catalogue / déjà en stock, cotes mesurées), IA
//!    (seulement pour un achat), forme dans la liste de `formes.toml` (« Outil non répertorié ?
//!    Le suggérer... » en fenêtre interne), référence pour un achat, photo (fichier ou
//!    glisser-déposer).
//! 2. Préremplir par IA (sautée sans achat ou sans IA) : lien de la page, requête directe si
//!    elle est réglée dans les Options, sinon consigne à copier et réponse à coller.
//! 3. Dimensions : champs générés par la table des formes, dessin 2D coté (codes = champs) ou
//!    vue 3D, en visualisation seule.
//! 4. Référence et achat (sautée sans achat) : fournisseur de la base (« Ajouter... » en tête),
//!    prix TTC (HT en option), quantité ; catalogue en ligne MakerCraft grisé.
//! 5. Montage et stock : pince ER11 préconisée d'après la queue, proposée à la liste d'achat si
//!    absente ; exemplaires et seuil.
//! 6. Vérification : résumé, numéro T et numéro personnel facultatif, « Prévisualiser la fiche »
//!    (PDF temporaire en plein écran, effacé s'il n'est ni enregistré ni imprimé).
//!
//! L'assistant ouvre sa propre connexion à la base d'outils : il marche aussi bien dans
//! MakerCraft que dans le bac à sable de développement.

pub mod dessin;
pub mod formes;
pub mod ia;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;

use eframe::egui::{self, Color32, ColorImage, CornerRadius, Frame, Margin, Rect, RichText, Sense, Stroke, TextureHandle, TextureOptions, Ui, vec2};
use makercraft_assistant_ui::{Aide, Assistant, Etape, Reglages, Style, champs};
use makercraft_fiches as fiches;
use makercraft_tooldb::{ACCESSORY_FAMILIES, Accessory, MoveKind, Reception as Entree, Supplier, Tool, ToolDb, parse_ai_answer};
use serde::{Deserialize, Serialize};

use self::dessin::mm;
use self::formes::{Forme, Formes};
use self::ia::ReglagesIa;

/// Valeurs reprises d'une réception à l'autre (Options > Assistants > mémoire).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Memoire {
    pub forme: String,
    pub fournisseur: String,
    pub seuil: Option<u32>,
    pub achat: Option<bool>,
}

/// Ce dont l'assistant a besoin de l'application.
#[derive(Debug, Clone, PartialEq)]
pub struct Contexte {
    /// Dossier de la base d'outils.
    pub dossier_outils: PathBuf,
    /// Dossier où ranger les photos des outils.
    pub dossier_photos: PathBuf,
    /// Bibliothèque de modèles SolidCraft (ER11.sc pour la pince).
    pub dossier_bibliotheque: PathBuf,
    pub assistants: Reglages,
    pub ia: ReglagesIa,
    pub fiches: fiches::Reglages,
    /// « MakerCraft 0.1.2 bêta ... », imprimé en pied de fiche.
    pub logiciel: String,
    /// Adresse de la page d'aide de l'assistant.
    pub aide: String,
    pub memoire: Memoire,
    /// Date du jour AAAA-MM-JJ.
    pub date: String,
}

/// Pinces ER11 proposées.
const PINCES: [f64; 7] = [2.0, 3.0, 3.175, 4.0, 5.0, 6.0, 6.35];

enum Modale {
    Fournisseur(Supplier, String),
    Suggestion(String),
}

struct Apercu {
    pages: Vec<TextureHandle>,
    pdf: Vec<u8>,
    temp: PathBuf,
    garde: bool,
    message: String,
}

/// Photo choisie et sa vignette.
struct Photo {
    octets: Vec<u8>,
    ext: String,
    texture: Option<TextureHandle>,
}

pub struct Reception {
    ctx: Contexte,
    db: Option<ToolDb>,
    erreur_db: Option<String>,
    formes: Formes,
    outils: Vec<Tool>,
    fournisseurs: Vec<Supplier>,
    // étape 1
    achat: bool,
    avec_ia: bool,
    forme: usize,
    banque: Option<String>,
    reference: String,
    photo: Option<Photo>,
    // étape 2
    lien: String,
    texte_page: String,
    reponse: String,
    note_ia: String,
    requete: Option<Receiver<Result<String, String>>>,
    photo_ia: Option<String>,
    // étape 3
    valeurs: BTreeMap<String, f64>,
    modifie: bool,
    nom: String,
    /// Dernier nom proposé d'après la forme et les cotes : tant que le nom de la fiche est vide
    /// ou égal à cette proposition, il suit les cotes ; dès qu'on le tape, il n'y touche plus.
    nom_auto: String,
    actif: Option<String>,
    // étape 4
    fournisseur: String,
    prix: f64,
    quantite: u32,
    // étape 5
    neufs: u32,
    service: u32,
    pince: f64,
    pince_auto: bool,
    seuil: u32,
    /// Vue 3D de la pince : aperçu SolidCraft du modèle de la bibliothèque (chargé une fois).
    apercu_pince: Option<Option<TextureHandle>>,
    note_pince: String,
    // étape 6
    perso: String,
    modale: Option<Modale>,
    apercu: Option<Apercu>,
    erreur_apercu: String,
    numero: Option<u32>,
}

fn ext_image(nom: &str) -> Option<String> {
    let e = Path::new(nom).extension()?.to_str()?.to_lowercase();
    match e.as_str() {
        "png" => Some("png".to_owned()),
        "jpg" | "jpeg" => Some("jpg".to_owned()),
        _ => None,
    }
}

fn texture(ctx: &egui::Context, nom: &str, octets: &[u8]) -> Option<TextureHandle> {
    let img = image::load_from_memory(octets).ok()?;
    let img = img.thumbnail(640, 640).to_rgba8();
    let ci = ColorImage::from_rgba_unmultiplied([img.width() as usize, img.height() as usize], img.as_raw());
    Some(ctx.load_texture(nom, ci, TextureOptions::LINEAR))
}

/// Image peinte dans un rectangle en gardant ses proportions.
fn peindre_image(ui: &mut Ui, t: &TextureHandle, max: egui::Vec2) {
    let s = t.size_vec2();
    let k = (max.x / s.x).min(max.y / s.y).min(1.0);
    ui.add(egui::Image::new((t.id(), s * k)).corner_radius(CornerRadius::same(8)));
}

impl Reception {
    pub fn new(ctx: Contexte) -> Self {
        let formes = Formes::integrees();
        let mut r = Self {
            db: None,
            erreur_db: None,
            outils: Vec::new(),
            fournisseurs: Vec::new(),
            achat: ctx.memoire.achat.unwrap_or(true),
            avec_ia: ctx.ia.directe(),
            forme: 0,
            banque: None,
            reference: String::new(),
            photo: None,
            lien: String::new(),
            texte_page: String::new(),
            reponse: String::new(),
            note_ia: String::new(),
            requete: None,
            photo_ia: None,
            valeurs: BTreeMap::new(),
            modifie: false,
            nom: String::new(),
            nom_auto: String::new(),
            actif: None,
            fournisseur: String::new(),
            prix: 0.0,
            quantite: 1,
            neufs: 1,
            service: 0,
            pince: 3.175,
            pince_auto: true,
            seuil: ctx.assistants.seuil,
            apercu_pince: None,
            note_pince: String::new(),
            perso: String::new(),
            modale: None,
            apercu: None,
            erreur_apercu: String::new(),
            numero: None,
            formes,
            ctx,
        };
        if r.ctx.assistants.memoire {
            if let Some(i) = r.formes.forme.iter().position(|f| f.id == r.ctx.memoire.forme) {
                r.forme = i;
            }
            r.fournisseur = r.ctx.memoire.fournisseur.clone();
            if let Some(s) = r.ctx.memoire.seuil {
                r.seuil = s;
            }
        }
        r.valeurs = r.forme_courante().valeurs_defaut(&r.formes);
        match ToolDb::open(&r.ctx.dossier_outils) {
            Ok(db) => r.db = Some(db),
            Err(e) => r.erreur_db = Some(e.to_string()),
        }
        r.relire();
        r.suivre_pince();
        r
    }

    /// Numéro T de l'outil créé, une fois l'assistant terminé.
    pub fn numero(&self) -> Option<u32> {
        self.numero
    }

    /// Valeurs à retenir pour la prochaine réception.
    pub fn memoire(&self) -> Memoire {
        Memoire { forme: self.forme_courante().id.clone(), fournisseur: self.fournisseur.clone(), seuil: Some(self.seuil), achat: Some(self.achat) }
    }

    /// Message de fin pour la barre d'état.
    pub fn bilan(&self) -> String {
        match self.numero {
            Some(n) => format!("T{n} réceptionné : {} x {}. L'étiquette s'imprime depuis la fiche.", self.exemplaires(), self.nom.trim()),
            None => String::new(),
        }
    }

    fn relire(&mut self) {
        let Some(db) = &self.db else { return };
        self.outils = db.tools().unwrap_or_default();
        self.fournisseurs = db.suppliers().unwrap_or_default();
    }

    fn forme_courante(&self) -> &Forme {
        let i = self.forme.min(self.formes.forme.len().saturating_sub(1));
        &self.formes.forme[i]
    }

    fn exemplaires(&self) -> u32 {
        if self.achat { self.quantite } else { self.neufs + self.service }
    }

    fn ttc(&self) -> f64 {
        if self.ctx.assistants.prix_ht { self.prix * (1.0 + self.ctx.assistants.tva_pct / 100.0) } else { self.prix }
    }

    fn v(&self, code: &str) -> Option<f64> {
        self.valeurs.get(code).copied()
    }

    /// La pince suit le Ø de queue tant qu'on ne l'a pas changée à la main.
    fn suivre_pince(&mut self) {
        if self.pince_auto {
            let q = self.v("D2").unwrap_or(3.175);
            self.pince = PINCES.iter().copied().min_by(|a, b| (a - q).abs().total_cmp(&(b - q).abs())).unwrap_or(q);
        }
    }

    fn choisir_forme(&mut self, i: usize) {
        if i == self.forme {
            return;
        }
        self.forme = i;
        let d = self.forme_courante().valeurs_defaut(&self.formes);
        // on garde les cotes communes déjà saisies
        let mut v = d;
        for (k, x) in &self.valeurs {
            if v.contains_key(k) && self.modifie {
                v.insert(k.clone(), *x);
            }
        }
        self.forme_courante().calculer(&mut v);
        self.valeurs = v;
        self.banque = None;
        self.suivre_pince();
    }

    fn prendre_outil(&mut self, t: &Tool) {
        if let Some(i) = self.formes.par_type(&t.kind) {
            self.forme = i;
            self.valeurs = self.forme_courante().valeurs_defaut(&self.formes);
        }
        let mut set = |k: &str, x: Option<f64>| {
            if let Some(x) = x
                && self.valeurs.contains_key(k)
            {
                self.valeurs.insert(k.to_owned(), x);
            }
        };
        set("D1", Some(t.diameter_mm));
        set("Z", Some(f64::from(t.flutes)));
        set("L2", t.flute_length_mm);
        set("D2", t.shank_mm);
        set("A", t.angle_deg);
        set("D3", t.tip_diameter_mm);
        let f = self.forme_courante().clone();
        f.calculer(&mut self.valeurs);
        self.banque = Some(t.id.clone());
        self.modifie = false;
        if self.nom.trim().is_empty() {
            self.nom = t.name.clone();
        }
        self.suivre_pince();
    }

    fn nom_propose(&self) -> String {
        let f = self.forme_courante();
        let mut n = f.nom.clone();
        if let Some(a) = self.v("A")
            && f.cotes.iter().any(|c| c == "A")
        {
            n.push_str(&format!(" {} °", mm(a)));
        }
        if let Some(d) = self.v("D1").filter(|_| f.cotes.iter().any(|c| c == "D1")) {
            n.push_str(&format!(" Ø {}", mm(d)));
        }
        if let Some(z) = self.v("Z").filter(|_| f.cotes.iter().any(|c| c == "Z")) {
            n.push_str(&format!(" {} dent{}", z as u32, if z >= 2.0 { "s" } else { "" }));
        }
        n
    }

    /// Applique la réponse de l'IA : seuls les champs sûrs sont repris, le reste se mesure.
    fn appliquer_reponse(&mut self) {
        let a = parse_ai_answer(&self.reponse);
        let mut pris = Vec::new();
        if let Some(k) = &a.kind
            && let Some(i) = self.formes.par_type(k)
        {
            self.choisir_forme(i);
            pris.push("forme");
        }
        for (code, x, quoi) in [("D1", a.diameter_mm, "Ø"), ("L2", a.flute_length_mm, "longueur de coupe"), ("L1", a.total_length_mm, "longueur totale"), ("D2", a.shank_mm, "queue"), ("A", a.angle_deg, "angle"), ("Z", a.flutes.map(f64::from), "dents")] {
            if let Some(x) = x
                && self.valeurs.contains_key(code)
            {
                self.valeurs.insert(code.to_owned(), x);
                pris.push(quoi);
            }
        }
        let f = self.forme_courante().clone();
        f.calculer(&mut self.valeurs);
        self.modifie = true;
        if let Some(n) = a.name {
            self.nom = n;
            pris.push("nom");
        }
        self.photo_ia = ia::photo_proposee(&self.reponse);
        self.suivre_pince();
        self.note_ia = if pris.is_empty() { "Rien de lisible dans la réponse : saisis les cotes à la main.".to_owned() } else { format!("Repris : {}. Vérifie chaque cote outil en main.", pris.join(", ")) };
    }

    fn charger_photo(&mut self, octets: Vec<u8>, ext: String) {
        self.photo = Some(Photo { octets, ext, texture: None });
    }

    fn choisir_photo(&mut self) {
        let Some(p) = rfd::FileDialog::new().add_filter("Image", &["png", "jpg", "jpeg"]).pick_file() else { return };
        if let (Ok(o), Some(e)) = (std::fs::read(&p), ext_image(&p.to_string_lossy())) {
            self.charger_photo(o, e);
        }
    }

    /// Fichiers glissés sur la fenêtre : image = photo, raccourci ou texte = lien du produit.
    fn depots(&mut self, ctx: &egui::Context) {
        let fichiers = ctx.input(|i| i.raw.dropped_files.clone());
        for f in fichiers {
            let nom = f.path().to_string_lossy().into_owned();
            let octets = f.bytes().unwrap_or_default();
            if let Some(e) = ext_image(&nom) {
                self.charger_photo(octets, e);
            } else if let Some(l) = ia::lien_de_fichier(&nom, &String::from_utf8_lossy(&octets)) {
                self.lien = l;
            }
        }
    }

    fn outil_final(&self, db: &ToolDb) -> makercraft_tooldb::Result<String> {
        if let Some(id) = &self.banque
            && !self.modifie
        {
            return Ok(id.clone());
        }
        let f = self.forme_courante();
        let d1 = self.v("D1").or(self.v("D3")).unwrap_or(1.0);
        let id = format!("perso-{}-{}-{}", f.kind, mm(d1), db.next_number()?);
        let t = Tool {
            id: id.clone(),
            name: self.nom.trim().to_owned(),
            kind: f.kind.clone(),
            diameter_mm: d1,
            flutes: self.v("Z").map_or(1, |z| z.round().max(1.0) as u32),
            angle_deg: self.v("A"),
            tip_diameter_mm: self.v("D3"),
            flute_length_mm: self.v("L2").filter(|x| *x > 0.0),
            shank_mm: self.v("D2").filter(|x| *x > 0.0),
        };
        db.save_user_tool(&t)?;
        Ok(id)
    }

    /// Numéro que prendra l'outil (et s'il s'agit d'un réappro).
    fn numero_prevu(&self) -> Option<(u32, bool)> {
        let db = self.db.as_ref()?;
        if let Some(id) = &self.banque
            && !self.modifie
            && let Ok(Some(n)) = db.number_for(id, &self.reference)
        {
            return Some((n, true));
        }
        db.next_number().ok().map(|n| (n, false))
    }

    fn fiche(&self, numero: u32) -> fiches::FicheOutil {
        let f = self.forme_courante();
        let cotes = f
            .cotes
            .iter()
            .filter_map(|c| {
                let d = self.formes.cote.get(c)?;
                let v = self.v(c)?;
                let u = if d.unite.is_empty() { String::new() } else { format!(" {}", d.unite) };
                Some(fiches::Cote { code: c.clone(), nom: d.nom.clone(), valeur: if d.entier { format!("{}", v.round() as i64) } else { format!("{}{u}", mm(v)) } })
            })
            .collect();
        let mut achat = Vec::new();
        if self.achat {
            if !self.reference.trim().is_empty() {
                achat.push(("Référence".to_owned(), self.reference.trim().to_owned()));
            }
            if !self.fournisseur.trim().is_empty() {
                achat.push(("Fournisseur".to_owned(), self.fournisseur.trim().to_owned()));
            }
            if self.prix > 0.0 {
                achat.push(("Prix unitaire TTC".to_owned(), format!("{} €", mm((self.ttc() * 100.0).round() / 100.0))));
            }
        }
        achat.push(("Pince".to_owned(), format!("ER11 {} mm", mm(self.pince))));
        achat.push(("Exemplaires".to_owned(), self.exemplaires().to_string()));
        achat.push(("Seuil de réappro".to_owned(), format!("{} neuf(s)", self.seuil)));
        fiches::FicheOutil { numero, perso: self.perso.trim().to_owned(), nom: self.nom.trim().to_owned(), forme: f.nom.clone(), cotes, achat, remarque: String::new(), date: self.ctx.date.clone() }
    }

    fn compiler(&self, numero: u32) -> fiches::Result<fiches::Document> {
        let photo = self.photo.as_ref().map(|p| fiches::Image { octets: p.octets.clone(), ext: p.ext.clone() });
        fiches::fiche_outil(&self.fiche(numero), photo, &self.ctx.fiches, &self.ctx.logiciel)
    }

    fn previsualiser(&mut self, ctx: &egui::Context) {
        let n = self.numero_prevu().map_or(0, |x| x.0);
        match self.compiler(n) {
            Ok(doc) => {
                let pages = doc
                    .pages
                    .iter()
                    .enumerate()
                    .map(|(i, p)| ctx.load_texture(format!("apercu-fiche-{i}"), ColorImage::from_rgba_premultiplied([p.largeur as usize, p.hauteur as usize], &p.rgba), TextureOptions::LINEAR))
                    .collect();
                let temp = std::env::temp_dir().join(format!("{}.pdf", fiches::nom_fichier(&self.ctx.fiches.motif, &self.fiche(n))));
                let message = match std::fs::write(&temp, &doc.pdf) {
                    Ok(()) => String::new(),
                    Err(e) => format!("PDF temporaire non écrit : {e}"),
                };
                self.apercu = Some(Apercu { pages, pdf: doc.pdf, temp, garde: false, message });
                self.erreur_apercu.clear();
            }
            Err(e) => self.erreur_apercu = e.to_string(),
        }
    }

    fn fermer_apercu(&mut self) {
        if let Some(a) = self.apercu.take()
            && !a.garde
            && self.ctx.fiches.effacer_apercu
        {
            let _ = std::fs::remove_file(&a.temp);
        }
    }

    // --- étapes ---

    fn etape_type(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, "Nature", |ui| {
            champs::coche(ui, st, &mut self.achat, "Achat (cotes catalogue)", "Déjà en stock (cotes mesurées)");
            if self.achat {
                champs::coche(ui, st, &mut self.avec_ia, "Préremplir avec l'IA", "Sans l'IA (saisie à la main)");
            } else {
                champs::note(ui, st, "Pour remplir le magasin avec les outils que tu as déjà : mesure-les au pied à coulisse, outil en main.");
            }
        });
        champs::groupe(ui, st, "Outil", |ui| {
            let noms: Vec<String> = self.formes.forme.iter().map(|f| f.nom.clone()).collect();
            let mut choix = None;
            champs::ligne(ui, st, "Forme", |ui| {
                egui::ComboBox::from_id_salt("recep-forme").width(260.0).selected_text(noms.get(self.forme).cloned().unwrap_or_default()).show_ui(ui, |ui| {
                    for (i, n) in noms.iter().enumerate() {
                        if ui.selectable_label(i == self.forme, n).clicked() {
                            choix = Some(i);
                        }
                    }
                });
            });
            if let Some(i) = choix {
                self.choisir_forme(i);
            }
            ui.horizontal(|ui| {
                ui.add_space(champs::LIBELLE + 8.0);
                if ui.link("Outil non répertorié ? Le suggérer...").clicked() {
                    self.modale = Some(Modale::Suggestion(String::new()));
                }
            });
            let kind = self.forme_courante().kind.clone();
            let liste: Vec<Tool> = self.outils.iter().filter(|t| t.kind == kind).cloned().collect();
            let mut pris = None;
            champs::ligne(ui, st, "Partir de la banque", |ui| {
                let cur = self.banque.as_ref().and_then(|id| liste.iter().find(|t| &t.id == id)).map_or("aucun (facultatif)".to_owned(), |t| t.name.clone());
                egui::ComboBox::from_id_salt("recep-banque").width(360.0).selected_text(cur).show_ui(ui, |ui| {
                    for t in &liste {
                        if ui.selectable_label(self.banque.as_deref() == Some(t.id.as_str()), &t.name).clicked() {
                            pris = Some(t.clone());
                        }
                    }
                });
            });
            if let Some(t) = pris {
                self.prendre_outil(&t);
            }
            if self.achat {
                champs::ligne(ui, st, "Référence fabricant", |ui| champs::texte(ui, &mut self.reference, "ex. HAM 40-5680-4", 300.0));
            }
        });
        champs::groupe(ui, st, "Photo de l'outil", |ui| {
            ui.horizontal(|ui| {
                if champs::bouton(ui, st, "Choisir une photo...", false, true).clicked() {
                    self.choisir_photo();
                }
                champs::bouton(ui, st, "Webcam", false, false).on_disabled_hover_text("Capture à la webcam : dans une prochaine version");
                if self.photo.is_some() && champs::bouton(ui, st, "Retirer", false, true).clicked() {
                    self.photo = None;
                }
            });
            champs::note(ui, st, if self.achat && self.avec_ia { "Ou glisse une image sur la fenêtre. L'IA peut aussi en proposer une à l'étape suivante." } else { "Ou glisse une image sur la fenêtre." });
        });
    }

    fn etape_ia(&mut self, ui: &mut Ui, st: &Style) {
        if let Some(rx) = &self.requete {
            match rx.try_recv() {
                Ok(Ok(rep)) => {
                    self.reponse = rep;
                    self.requete = None;
                    self.appliquer_reponse();
                }
                Ok(Err(e)) => {
                    self.note_ia = format!("L'IA n'a pas répondu : {e}");
                    self.requete = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => ui.ctx().request_repaint_after(std::time::Duration::from_millis(200)),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => self.requete = None,
            }
        }
        champs::groupe(ui, st, "Page du produit", |ui| {
            champs::ligne(ui, st, "Lien", |ui| champs::texte(ui, &mut self.lien, "colle ou glisse le lien de la page", 340.0));
            ui.add(egui::TextEdit::multiline(&mut self.texte_page).hint_text("Texte de la page produit (facultatif)").desired_rows(3).desired_width(f32::INFINITY));
        });
        let directe = self.ctx.ia.directe();
        champs::groupe(ui, st, if directe { "Requête à ton IA" } else { "Copier-coller avec ton IA" }, |ui| {
            if directe {
                ui.horizontal(|ui| {
                    let libre = self.requete.is_none();
                    if champs::bouton(ui, st, "Lancer la requête", true, libre).clicked() {
                        self.requete = Some(ia::lancer(&self.ctx.ia, &self.reference, &self.lien, &self.texte_page));
                        self.note_ia = "Requête envoyée...".to_owned();
                    }
                    if !libre {
                        ui.spinner();
                    }
                    ui.label(RichText::new(format!("{} · {}", self.ctx.ia.adresse, self.ctx.ia.modele)).size(12.0).color(st.discret));
                });
            } else {
                ui.horizontal(|ui| {
                    if champs::bouton(ui, st, "Copier la consigne", false, true).clicked() {
                        ui.ctx().copy_text(ia::consigne(&self.ctx.ia, &self.reference, &self.lien, &self.texte_page));
                        self.note_ia = "Consigne copiée : colle-la dans ton IA.".to_owned();
                    }
                    let lien = self.ctx.ia.lien_web.trim().to_owned();
                    if champs::bouton(ui, st, "Ouvrir mon IA", false, !lien.is_empty()).clicked() {
                        ui.ctx().open_url(egui::OpenUrl::new_tab(lien));
                    }
                });
                champs::note(ui, st, "Réglage de l'IA (lien, requête directe) : Options > IA.");
            }
            ui.add(egui::TextEdit::multiline(&mut self.reponse).hint_text("Réponse de l'IA (colle-la ici)").desired_rows(5).desired_width(f32::INFINITY));
            if champs::bouton(ui, st, "Appliquer la réponse", false, !self.reponse.trim().is_empty()).clicked() {
                self.appliquer_reponse();
            }
            if !self.note_ia.is_empty() {
                champs::note(ui, st, &self.note_ia);
            }
        });
    }

    fn etape_dimensions(&mut self, ui: &mut Ui, st: &Style) {
        let f = self.forme_courante().clone();
        let titre = if self.achat { "Cotes catalogue" } else { "Cotes mesurées" };
        let mut change = false;
        champs::groupe(ui, st, titre, |ui| {
            for code in &f.cotes {
                let Some(d) = self.formes.cote.get(code).cloned() else { continue };
                let calc = f.calculee(code);
                let lib = format!("{code}   {}", d.nom);
                champs::ligne(ui, st, &lib, |ui| {
                    let v = self.valeurs.entry(code.clone()).or_insert(d.defaut);
                    let r = if d.entier {
                        let mut n = v.round().max(0.0) as u32;
                        let r = ui.add_enabled_ui(!calc, |ui| champs::entier(ui, &mut n, d.min as u32, d.max as u32, &d.unite)).inner;
                        *v = f64::from(n);
                        r
                    } else {
                        ui.add_enabled_ui(!calc, |ui| champs::nombre(ui, v, d.min, d.max, &d.unite)).inner
                    };
                    if r.changed() {
                        change = true;
                    }
                    if r.has_focus() || r.hovered() || r.dragged() {
                        self.actif = Some(code.clone());
                    }
                    if calc {
                        ui.label(RichText::new("calculée").size(12.0).color(st.discret));
                    }
                });
            }
        });
        if change {
            f.calculer(&mut self.valeurs);
            self.modifie = true;
            self.suivre_pince();
        }
        for e in f.erreurs(&self.valeurs) {
            champs::alerte(ui, st, &e);
        }
        // nom proposé d'après la forme et les cotes, sans bouton : il suit tant qu'on ne le tape pas
        let propose = self.nom_propose();
        if self.nom.trim().is_empty() || self.nom == self.nom_auto {
            self.nom.clone_from(&propose);
        }
        self.nom_auto = propose;
        champs::groupe(ui, st, "Nom de la fiche", |ui| {
            let w = ui.available_width().min(420.0);
            champs::texte(ui, &mut self.nom, "ex. Fraise plate Ø 3,175 2 dents", w);
            champs::note(ui, st, "Proposé d'après la forme et les cotes ; tu peux le changer.");
        });
    }

    fn etape_achat(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, "Fournisseur", |ui| {
            let mut ajouter = false;
            champs::ligne(ui, st, "Fournisseur", |ui| {
                let cur = if self.fournisseur.is_empty() { "choisir...".to_owned() } else { self.fournisseur.clone() };
                egui::ComboBox::from_id_salt("recep-fournisseur").width(300.0).selected_text(cur).show_ui(ui, |ui| {
                    if ui.selectable_label(false, RichText::new("Ajouter...").strong()).clicked() {
                        ajouter = true;
                    }
                    ui.separator();
                    for s in &self.fournisseurs {
                        ui.selectable_value(&mut self.fournisseur, s.name.clone(), &s.name);
                    }
                });
            });
            if ajouter {
                self.modale = Some(Modale::Fournisseur(Supplier::default(), String::new()));
            }
            if let Some(s) = self.fournisseurs.iter().find(|s| s.name == self.fournisseur && !s.site.is_empty()) {
                ui.horizontal(|ui| {
                    ui.add_space(champs::LIBELLE + 8.0);
                    ui.hyperlink_to(&s.site, &s.site);
                });
            }
            ui.horizontal(|ui| {
                ui.add_space(champs::LIBELLE + 8.0);
                champs::bouton(ui, st, "Consulter le catalogue en ligne MakerCraft", false, false).on_disabled_hover_text("Catalogue en ligne : à venir");
            });
        });
        champs::groupe(ui, st, "Prix et quantité", |ui| {
            let ht = self.ctx.assistants.prix_ht;
            champs::ligne(ui, st, if ht { "Prix unitaire HT" } else { "Prix unitaire TTC" }, |ui| {
                champs::nombre(ui, &mut self.prix, 0.0, 2000.0, "€");
                if ht && self.prix > 0.0 {
                    ui.label(RichText::new(format!("soit {} € TTC", mm((self.ttc() * 100.0).round() / 100.0))).size(12.5).color(st.faible));
                }
            });
            champs::ligne(ui, st, "Quantité reçue", |ui| champs::entier(ui, &mut self.quantite, 1, 500, ""));
        });
    }

    fn etape_montage(&mut self, ui: &mut Ui, st: &Style) {
        champs::groupe(ui, st, "Pince", |ui| {
            let mut choix = None;
            champs::ligne(ui, st, "Pince ER11 préconisée", |ui| {
                egui::ComboBox::from_id_salt("recep-pince").width(160.0).selected_text(format!("{} mm", mm(self.pince))).show_ui(ui, |ui| {
                    for c in PINCES {
                        if ui.selectable_label((c - self.pince).abs() < 1e-6, format!("{} mm", mm(c))).clicked() {
                            choix = Some(c);
                        }
                    }
                });
                if !self.pince_auto && champs::bouton(ui, st, "Suivre la queue", false, true).clicked() {
                    self.pince_auto = true;
                    self.suivre_pince();
                }
            });
            if let Some(c) = choix {
                self.pince = c;
                self.pince_auto = false;
            }
            let stock = self.db.as_ref().and_then(|db| db.collet_for(self.pince).ok().flatten());
            match &stock {
                Some(a) if a.qty > 0 => champs::note(ui, st, &format!("En stock : {} x {}.", a.qty, a.name)),
                _ => {
                    champs::alerte(ui, st, &format!("Pas de pince ER11 {} mm en stock.", mm(self.pince)));
                    if self.ctx.assistants.accessoire_absent && champs::bouton(ui, st, "Ajouter à la liste d'achat", false, true).clicked() {
                        self.note_pince = self.pince_a_acheter(stock);
                    }
                }
            }
            if !self.note_pince.is_empty() {
                champs::note(ui, st, &self.note_pince);
            }
        });
        champs::groupe(ui, st, "Stock", |ui| {
            if self.achat {
                champs::ligne(ui, st, "Exemplaires reçus", |ui| ui.label(format!("{} neuf(s)", self.quantite)));
            } else {
                champs::ligne(ui, st, "Neufs", |ui| champs::entier(ui, &mut self.neufs, 0, 500, ""));
                champs::ligne(ui, st, "En service", |ui| champs::entier(ui, &mut self.service, 0, 50, ""));
            }
            champs::ligne(ui, st, "Seuil de réappro", |ui| champs::entier(ui, &mut self.seuil, 0, 50, "neuf(s)"));
        });
    }

    /// Ajoute la pince à la liste d'achat (en créant l'accessoire s'il n'existe pas).
    fn pince_a_acheter(&mut self, existante: Option<Accessory>) -> String {
        let Some(db) = &self.db else { return String::new() };
        let res = match existante {
            Some(a) => db.want_accessory(a.id, 1),
            None => db
                .save_accessory(&Accessory { family: ACCESSORY_FAMILIES[0].to_owned(), name: format!("ER11 {} mm", mm(self.pince)), diameter_mm: Some(self.pince), wanted: 1, ..Accessory::default() })
                .map(|_| ()),
        };
        match res {
            Ok(()) => format!("Pince ER11 {} mm ajoutée à la liste d'achat.", mm(self.pince)),
            Err(e) => format!("Liste d'achat : {e}"),
        }
    }

    fn etape_verif(&mut self, ui: &mut Ui, st: &Style) {
        let f = self.forme_courante().clone();
        champs::groupe(ui, st, "Résumé", |ui| {
            let mut lignes = vec![
                ("Outil", format!("{} · {}", f.nom, if self.nom.trim().is_empty() { "(sans nom)" } else { self.nom.trim() })),
                (
                    "Cotes",
                    f.cotes.iter().filter_map(|c| self.v(c).map(|v| format!("{c} {}", if self.formes.cote.get(c).is_some_and(|d| d.entier) { (v.round() as i64).to_string() } else { mm(v) }))).collect::<Vec<_>>().join(" · "),
                ),
            ];
            if self.achat {
                lignes.push(("Achat", format!("{} · {} · {} € TTC · {} reçu(s)", if self.reference.is_empty() { "-" } else { &self.reference }, if self.fournisseur.is_empty() { "-" } else { &self.fournisseur }, mm((self.ttc() * 100.0).round() / 100.0), self.quantite)));
            } else {
                lignes.push(("Stock", format!("{} neuf(s), {} en service", self.neufs, self.service)));
            }
            lignes.push(("Montage", format!("pince ER11 {} mm · seuil {}", mm(self.pince), self.seuil)));
            if self.photo.is_some() {
                lignes.push(("Photo", "jointe".to_owned()));
            }
            for (k, v) in lignes {
                champs::ligne(ui, st, k, |ui| ui.add(egui::Label::new(v).wrap()));
            }
        });
        champs::groupe(ui, st, "Numérotation", |ui| {
            let t = match self.numero_prevu() {
                Some((n, true)) => format!("T{n} (même référence au magasin : réappro)"),
                Some((n, false)) => format!("T{n} (numéro du G-code et de l'étiquette)"),
                None => "base d'outils indisponible".to_owned(),
            };
            champs::ligne(ui, st, "Numéro T", |ui| ui.label(RichText::new(t).strong()));
            champs::ligne(ui, st, "N° personnel (facultatif)", |ui| champs::texte(ui, &mut self.perso, "ex. A-03", 160.0));
        });
        champs::groupe(ui, st, "Fiche outil", |ui| {
            ui.horizontal(|ui| {
                if champs::bouton(ui, st, "Prévisualiser la fiche", false, true).clicked() {
                    self.previsualiser(ui.ctx());
                }
                if self.ctx.fiches.pdf_auto {
                    ui.label(RichText::new(format!("enregistrée d'office dans {}", self.ctx.fiches.dossier_fiches().display())).size(12.0).color(st.faible));
                }
            });
            if !self.erreur_apercu.is_empty() {
                champs::alerte(ui, st, &self.erreur_apercu);
            }
        });
    }

    fn modales(&mut self, ctx: &egui::Context, st: &Style) {
        let Some(m) = self.modale.take() else { return };
        let cadre = Frame::new().fill(st.fond).stroke(Stroke::new(1.0, st.filet)).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(18));
        self.modale = match m {
            Modale::Fournisseur(mut s, mut err) => {
                let mut fin = None;
                egui::Modal::new(egui::Id::unique("recep-fournisseur-ajout")).frame(cadre).show(ctx, |ui| {
                    ui.set_width(440.0);
                    ui.label(RichText::new("Nouveau fournisseur").strong().size(16.0));
                    ui.add_space(6.0);
                    champs::ligne(ui, st, "Nom", |ui| champs::texte(ui, &mut s.name, "ex. Sorotec", 220.0));
                    champs::ligne(ui, st, "Site", |ui| champs::texte(ui, &mut s.site, "https://...", 220.0));
                    champs::ligne(ui, st, "Remarque", |ui| champs::texte(ui, &mut s.note, "", 220.0));
                    if !err.is_empty() {
                        champs::alerte(ui, st, &err);
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if champs::bouton(ui, st, "Enregistrer", true, !s.name.trim().is_empty()).clicked() {
                            fin = Some(true);
                        }
                        if champs::bouton(ui, st, "Annuler", false, true).clicked() {
                            fin = Some(false);
                        }
                    });
                });
                match fin {
                    Some(true) => match self.db.as_ref().map(|db| db.save_supplier(&s)) {
                        Some(Ok(_)) => {
                            self.fournisseur = s.name.trim().to_owned();
                            self.relire();
                            None
                        }
                        Some(Err(e)) => {
                            err = e.to_string();
                            Some(Modale::Fournisseur(s, err))
                        }
                        None => None,
                    },
                    Some(false) => None,
                    None => Some(Modale::Fournisseur(s, err)),
                }
            }
            Modale::Suggestion(mut t) => {
                let mut fin = false;
                egui::Modal::new(egui::Id::unique("recep-suggestion")).frame(cadre).show(ctx, |ui| {
                    ui.set_width(460.0);
                    ui.label(RichText::new("Suggérer un outil non répertorié").strong().size(16.0));
                    champs::note(ui, st, "Décris la forme et ses cotes (une photo ou un lien aide beaucoup). Une nouvelle forme demande une mise à jour de MakerCraft.");
                    ui.add(egui::TextEdit::multiline(&mut t).desired_rows(5).desired_width(f32::INFINITY));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if champs::bouton(ui, st, "Envoyer par courriel", true, !t.trim().is_empty()).clicked() {
                            let corps: String = t.chars().map(|c| match c {
                                ' ' => "%20".to_owned(),
                                '\n' => "%0A".to_owned(),
                                '&' => "%26".to_owned(),
                                '?' => "%3F".to_owned(),
                                '#' => "%23".to_owned(),
                                c => c.to_string(),
                            }).collect();
                            ctx.open_url(egui::OpenUrl::new_tab(format!("mailto:makercraft@fe-be.fr?subject=Forme%20d'outil%20%C3%A0%20ajouter&body={corps}")));
                            fin = true;
                        }
                        if champs::bouton(ui, st, "Copier", false, !t.trim().is_empty()).clicked() {
                            ctx.copy_text(t.clone());
                        }
                        if champs::bouton(ui, st, "Fermer", false, true).clicked() {
                            fin = true;
                        }
                    });
                });
                (!fin).then_some(Modale::Suggestion(t))
            }
        };
    }

    fn apercu_ui(&mut self, ctx: &egui::Context, st: &Style) {
        if self.apercu.is_none() {
            return;
        }
        let n = self.numero_prevu().map_or(0, |x| x.0);
        let nom = fiches::nom_fichier(&self.ctx.fiches.motif, &self.fiche(n));
        let Some(a) = &mut self.apercu else { return };
        let ecran = ctx.content_rect();
        let mut fermer = false;
        egui::Modal::new(egui::Id::unique("recep-apercu")).backdrop_color(Color32::from_black_alpha(200)).frame(Frame::new().fill(st.panneau).corner_radius(CornerRadius::same(10)).inner_margin(Margin::same(14))).show(ctx, |ui| {
            ui.set_min_size(ecran.size() - vec2(60.0, 60.0));
            ui.set_max_size(ecran.size() - vec2(60.0, 60.0));
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Aperçu de la fiche · {nom}.pdf")).strong().size(15.0));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if champs::bouton(ui, st, "Fermer", false, true).clicked() {
                        fermer = true;
                    }
                    if champs::bouton(ui, st, "Imprimer", false, true).clicked() {
                        a.garde = true;
                        a.message = imprimer(&a.temp);
                    }
                    if champs::bouton(ui, st, "Enregistrer...", true, true).clicked()
                        && let Some(p) = rfd::FileDialog::new().add_filter("PDF", &["pdf"]).set_file_name(format!("{nom}.pdf")).save_file()
                    {
                        a.message = match std::fs::write(&p, &a.pdf) {
                            Ok(()) => {
                                a.garde = true;
                                format!("Enregistrée : {}", p.display())
                            }
                            Err(e) => format!("Non enregistrée : {e}"),
                        };
                    }
                    if !a.message.is_empty() {
                        ui.label(RichText::new(&a.message).size(12.5).color(st.faible));
                    }
                });
            });
            ui.add_space(6.0);
            egui::ScrollArea::both().auto_shrink([false, false]).show(ui, |ui| {
                let larg = ui.available_width();
                ui.vertical_centered(|ui| {
                    for t in &a.pages {
                        let s = t.size_vec2();
                        let k = ((larg - 20.0) / s.x).min((ecran.height() - 150.0) / s.y).min(1.5);
                        let (r, _) = ui.allocate_exact_size(s * k, Sense::hover());
                        ui.painter().rect_filled(r.translate(vec2(4.0, 6.0)), CornerRadius::same(2), Color32::from_black_alpha(90));
                        ui.painter().rect_filled(r, CornerRadius::same(2), Color32::WHITE);
                        ui.painter().image(t.id(), r, Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
                        ui.add_space(12.0);
                    }
                });
            });
        });
        if fermer {
            self.fermer_apercu();
        }
    }
}

/// Envoie le PDF à l'imprimante par défaut (verbe « imprimer » de Windows) ; ailleurs, l'ouvre.
fn imprimer(pdf: &Path) -> String {
    #[cfg(target_os = "windows")]
    let r = std::process::Command::new("powershell")
        .args(["-NoProfile", "-WindowStyle", "Hidden", "-Command", &format!("Start-Process -FilePath '{}' -Verb Print", pdf.display().to_string().replace('\'', "''"))])
        .spawn();
    #[cfg(not(target_os = "windows"))]
    let r = std::process::Command::new("xdg-open").arg(pdf).spawn();
    match r {
        Ok(_) => "Fiche envoyée à l'imprimante (le PDF est gardé).".to_owned(),
        Err(e) => format!("Impression impossible : {e}"),
    }
}

impl Assistant for Reception {
    fn titre(&self) -> String {
        "Réception d'un outil".to_owned()
    }

    fn icone(&self, p: &egui::Painter, r: Rect, c: Color32) {
        // fraise vue de profil
        let x = r.center().x;
        p.rect_filled(Rect::from_min_max(egui::pos2(x - 2.5, r.top()), egui::pos2(x + 2.5, r.center().y)), CornerRadius::same(1), c);
        for i in 0..3 {
            let y = r.center().y + i as f32 * 3.0;
            p.line_segment([egui::pos2(x - 3.5, y), egui::pos2(x + 3.5, y + 2.5)], Stroke::new(1.6, c));
        }
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![
            Etape::new("type", "Type d'outil", true),
            Etape::new("ia", "Préremplir par IA", self.achat && self.avec_ia),
            Etape::new("dimensions", "Dimensions", true),
            Etape::new("achat", "Référence et achat", self.achat),
            Etape::new("montage", "Montage et stock", true),
            Etape::new("verif", "Vérification", true),
        ]
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "type" => "Dis ce que tu ajoutes au magasin. Regarde l'outil lui-même, pas seulement la page produit : des fraises boule ont déjà été prises pour des plates.",
            "ia" => "Tout ce que l'IA doit lire se rassemble ici. Elle ne remplit que les champs sûrs ; les autres se mesurent.",
            "dimensions" => {
                if self.achat {
                    "Recopie les cotes du catalogue. Les codes du dessin sont ceux des champs."
                } else {
                    "Mesure au pied à coulisse, outil en main. Les codes du dessin sont ceux des champs."
                }
            }
            "achat" => "Le fournisseur vient de la liste des achats. Le prix sert à la liste d'achat et aux dépenses.",
            "montage" => "La pince est préconisée d'après le Ø de queue. Le seuil déclenche la liste d'achat.",
            _ => "Relis avant de créer la fiche. Le numéro T est celui du G-code et de l'étiquette.",
        }
        .to_owned()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if let Some(e) = &self.erreur_db {
            champs::alerte(ui, st, &format!("Base d'outils illisible : {e}"));
            return;
        }
        if matches!(etape, "type" | "ia") {
            self.depots(ui.ctx());
        }
        match etape {
            "type" => self.etape_type(ui, st),
            "ia" => self.etape_ia(ui, st),
            "dimensions" => self.etape_dimensions(ui, st),
            "achat" => self.etape_achat(ui, st),
            "montage" => self.etape_montage(ui, st),
            _ => self.etape_verif(ui, st),
        }
    }

    fn a_illustration(&self, etape: &str) -> bool {
        match etape {
            "type" | "ia" | "verif" => self.photo.is_some(),
            "dimensions" | "montage" => true,
            _ => false,
        }
    }

    fn illustration(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        match etape {
            "dimensions" | "montage" => {
                let r = ui.available_rect_before_wrap();
                ui.allocate_rect(r, Sense::hover());
                let p = ui.painter_at(r);
                if etape == "dimensions" {
                    let f = self.forme_courante();
                    dessin::outil(&p, r, f.profil, &self.valeurs, &f.cotes, self.actif.as_deref(), st);
                } else {
                    if self.apercu_pince.is_none() {
                        let png = makercraft_tooldb::bibliotheque::modele_famille(&self.ctx.dossier_bibliotheque, "Pinces ER11").and_then(|m| makercraft_tooldb::bibliotheque::apercu_3d(&m));
                        self.apercu_pince = Some(png.and_then(|o| texture(ui.ctx(), "recep-pince", &o)));
                    }
                    if let Some(Some(t)) = &self.apercu_pince {
                        let s = t.size_vec2();
                        let zone = r.shrink2(vec2(10.0, 30.0));
                        let k = (zone.width() / s.x).min(zone.height() / s.y);
                        p.image(t.id(), Rect::from_center_size(zone.center(), s * k), Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                    }
                    p.text(egui::pos2(r.center().x, r.bottom() - 8.0), egui::Align2::CENTER_BOTTOM, format!("Pince ER11 {} mm", mm(self.pince)), egui::FontId::proportional(13.0), st.faible);
                }
            }
            _ => {
                if let Some(ph) = &mut self.photo {
                    if ph.texture.is_none() {
                        ph.texture = texture(ui.ctx(), "recep-photo", &ph.octets);
                    }
                    match &ph.texture {
                        Some(t) => peindre_image(ui, t, ui.available_size()),
                        None => champs::note(ui, st, "Image illisible."),
                    }
                }
                if etape == "ia"
                    && let Some(url) = self.photo_ia.clone()
                {
                    ui.add_space(8.0);
                    champs::note(ui, st, "Photo proposée par l'IA :");
                    ui.hyperlink_to("voir", &url);
                    if champs::bouton(ui, st, "Garder cette photo", false, true).clicked() {
                        match ia::telecharger_image(&url) {
                            Ok((o, e)) => {
                                self.charger_photo(o, e);
                                self.photo_ia = None;
                            }
                            Err(e) => self.note_ia = format!("Photo non téléchargée : {e}"),
                        }
                    }
                }
            }
        }
    }

    fn bloque(&self, etape: &str) -> Option<String> {
        match etape {
            "dimensions" => {
                let f = self.forme_courante();
                if let Some(e) = f.erreurs(&self.valeurs).into_iter().next() {
                    Some(e)
                } else if self.nom.trim().is_empty() {
                    Some("Donne un nom à la fiche.".to_owned())
                } else {
                    None
                }
            }
            "montage" if !self.achat && self.neufs + self.service == 0 => Some("Indique au moins un exemplaire.".to_owned()),
            "ia" if self.requete.is_some() => Some("Requête en cours...".to_owned()),
            _ => self.db.is_none().then(|| "Base d'outils indisponible.".to_owned()),
        }
    }

    fn aide(&self, etape: &str) -> Aide {
        let texte = match etape {
            "type" => "« Achat » : un outil que tu viens de recevoir, avec sa référence et ses cotes catalogue. « Déjà en stock » : un outil de l'atelier que tu ajoutes au magasin, cotes mesurées. La forme décide des cotes demandées ensuite.",
            "ia" => "En copier-coller, MakerCraft ne se connecte à rien : copie la consigne, colle-la dans ton IA, puis colle sa réponse. Avec la requête directe (Options > IA), le bouton fait tout. Tu peux glisser un raccourci Internet (.url) sur la fenêtre.",
            "dimensions" => "D1 Ø de coupe, D2 Ø de queue, D3 Ø de pointe, L1 longueur totale, L2 longueur de coupe, R1 rayon de bout, A angle de pointe, Z nombre de dents. La cote du champ survolé s'allume en orange sur le dessin.",
            "achat" => "« Ajouter... » en tête de liste crée un fournisseur. Les prix sont TTC ; la saisie HT se règle dans Options > Assistants, avec le taux de TVA.",
            "montage" => "La pince ER11 doit avoir le Ø de la queue. Si elle manque, ajoute-la à la liste d'achat : elle apparaîtra dans l'onglet Achats.",
            _ => "Le numéro T ne change jamais et n'est jamais redonné. Le numéro personnel est libre (ancien marquage de la boîte, par exemple). « Prévisualiser la fiche » produit un PDF temporaire, effacé à la fermeture s'il n'est ni enregistré ni imprimé.",
        };
        Aide { texte: texte.to_owned(), page: Some(self.ctx.aide.clone()) }
    }

    fn libelle_fin(&self) -> String {
        "Créer la fiche".to_owned()
    }

    fn terminer(&mut self) -> Result<(), String> {
        let Some(db) = &self.db else { return Err("base d'outils indisponible".to_owned()) };
        let nom = self.nom.trim().to_owned();
        let r = (|| -> makercraft_tooldb::Result<u32> {
            let tool_id = self.outil_final(db)?;
            let e = Entree {
                tool_id,
                name: nom.clone(),
                maker_ref: if self.achat { self.reference.trim().to_owned() } else { String::new() },
                supplier: if self.achat { self.fournisseur.trim().to_owned() } else { String::new() },
                price_eur: if self.achat { (self.ttc() * 100.0).round() / 100.0 } else { 0.0 },
                qty: self.exemplaires(),
                threshold: self.seuil,
                collet_mm: Some(self.pince),
                perso_no: self.perso.trim().to_owned(),
                photo: String::new(),
            };
            let n = db.receive(&e, &self.ctx.date)?;
            if !self.achat && self.service > 0 {
                db.record_move(n, MoveKind::MiseEnService, self.service, "déjà en stock", &self.ctx.date)?;
            }
            let mut it = db.stock_item(n)?;
            if let Some(ph) = &self.photo {
                std::fs::create_dir_all(&self.ctx.dossier_photos)?;
                let p = self.ctx.dossier_photos.join(format!("T{n}.{}", ph.ext));
                std::fs::write(&p, &ph.octets)?;
                it.photo = p.to_string_lossy().into_owned();
            }
            if let Some(l1) = self.v("L1").filter(|_| it.note.is_empty()) {
                it.note = format!("longueur totale {} mm", mm(l1));
            }
            db.update_stock_item(&it)?;
            Ok(n)
        })();
        let n = r.map_err(|e| e.to_string())?;
        self.numero = Some(n);
        if self.ctx.fiches.pdf_auto
            && let Ok(doc) = self.compiler(n)
        {
            let _ = fiches::enregistrer(&doc.pdf, &self.ctx.fiches.dossier_fiches(), &self.ctx.fiches.motif, &self.fiche(n));
        }
        self.fermer_apercu();
        Ok(())
    }

    fn par_dessus(&mut self, ctx: &egui::Context, st: &Style) {
        self.modales(ctx, st);
        self.apercu_ui(ctx, st);
    }
}

impl Drop for Reception {
    fn drop(&mut self) {
        self.fermer_apercu();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contexte(nom: &str) -> Contexte {
        let d = std::env::temp_dir().join(format!("mc-recep-test-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        Contexte {
            dossier_outils: d.join("outils"),
            dossier_photos: d.join("photos"),
            dossier_bibliotheque: d.join("bibliotheque"),
            assistants: Reglages::default(),
            ia: ReglagesIa::default(),
            fiches: fiches::Reglages::default(),
            logiciel: "MakerCraft essai".into(),
            aide: "https://makercraft.fe-be.fr/aide/".into(),
            memoire: Memoire::default(),
            date: "2026-12-06".into(),
        }
    }

    #[test]
    fn etapes_masquees_et_reception() {
        let mut r = Reception::new(contexte("etapes"));
        assert!(r.db.is_some());
        let actives = |r: &Reception| r.etapes().iter().filter(|e| e.active).count();
        assert_eq!(actives(&r), 5, "achat sans IA");
        r.achat = false;
        assert_eq!(actives(&r), 4, "déjà en stock : ni IA ni achat");
        r.neufs = 2;
        r.service = 1;
        r.valeurs.insert("D2".into(), 6.0);
        r.suivre_pince();
        assert_eq!(r.pince, 6.0);
        r.nom = r.nom_propose();
        assert!(r.nom.starts_with("Fraise plate"));
        assert!(r.bloque("dimensions").is_none());
        r.perso = "A-03".into();
        if let Err(e) = r.terminer() {
            panic!("{e}");
        }
        let n = r.numero().unwrap_or(0);
        let db = ToolDb::open(&r.ctx.dossier_outils).unwrap_or_else(|e| panic!("{e}"));
        let it = db.stock_item(n).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(it.counts, [2, 1, 0, 0]);
        assert_eq!(it.perso_no, "A-03");
        assert!(it.tool_id.starts_with("perso-flat-"));
    }

    #[test]
    fn reponse_de_l_ia() {
        let mut r = Reception::new(contexte("ia"));
        r.reponse = "nom : Fraise boule HAM\ntype : boule\ndiametre : 4\nqueue : 6\ndents : 2\nphoto : https://img.example/f.jpg".into();
        r.appliquer_reponse();
        assert_eq!(r.forme_courante().id, "boule");
        assert_eq!(r.v("R1"), Some(2.0));
        assert_eq!(r.pince, 6.0);
        assert_eq!(r.photo_ia.as_deref(), Some("https://img.example/f.jpg"));
    }
}
