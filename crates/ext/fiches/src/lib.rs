//! Fiches imprimables de MakerCraft : fiche outil (assistant de réception, fiche de l'atelier
//! Outils), fiche accessoire et étiquette d'outil.
//!
//! Le moteur est Typst, embarqué comme bibliothèque (crate `typst-as-lib`, Apache-2.0) : une
//! fiche est un modèle `.typ` qui reçoit ses données en JSON (`sys.inputs.donnees`). Un modèle
//! par défaut est livré dans l'exécutable ; un modèle du même nom posé dans le dossier des
//! modèles (Options > Fiches et documents) le remplace, et peut charger ses propres images.
//! La compilation donne directement le PDF et les images de l'aperçu, sans navigateur.

use std::path::{Path, PathBuf};

use makercraft_langue::tf;
use serde::{Deserialize, Serialize};
use typst::foundations::{Dict, IntoValue};
use typst::layout::PagedDocument;
use typst_as_lib::TypstEngine;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;

/// Modèle livré de la fiche outil.
pub const MODELE_FICHE_OUTIL: &str = include_str!("../modeles/fiche-outil.typ");
/// Nom de fichier du modèle de fiche outil dans le dossier des modèles.
pub const FICHIER_FICHE_OUTIL: &str = "fiche-outil.typ";
/// Modèle livré de l'étiquette d'outil (50 x 25 mm).
pub const MODELE_ETIQUETTE: &str = include_str!("../modeles/etiquette.typ");
pub const FICHIER_ETIQUETTE: &str = "etiquette.typ";
/// Modèle livré de la fiche accessoire.
pub const MODELE_FICHE_ACCESSOIRE: &str = include_str!("../modeles/fiche-accessoire.typ");
pub const FICHIER_FICHE_ACCESSOIRE: &str = "fiche-accessoire.typ";
/// Modèle livré de la fiche de gamme d'un projet (t063).
pub const MODELE_FICHE_GAMME: &str = include_str!("../modeles/fiche-gamme.typ");
pub const FICHIER_FICHE_GAMME: &str = "fiche-gamme.typ";
/// Modèle livré du gabarit papier à l'échelle 1 (t270).
pub const MODELE_GABARIT: &str = include_str!("../modeles/gabarit.typ");
pub const FICHIER_GABARIT: &str = "gabarit.typ";
/// Modèle livré du guide « Ranger ses projets dans le Nuage » (t015).
pub const MODELE_GUIDE_NUAGE: &str = include_str!("../modeles/guide-nuage.typ");
pub const FICHIER_GUIDE_NUAGE: &str = "guide-nuage.typ";

/// Modèles livrés : nom de fichier et contenu.
pub const MODELES: [(&str, &str); 6] = [
    (FICHIER_FICHE_OUTIL, MODELE_FICHE_OUTIL),
    (FICHIER_ETIQUETTE, MODELE_ETIQUETTE),
    (FICHIER_FICHE_ACCESSOIRE, MODELE_FICHE_ACCESSOIRE),
    (FICHIER_FICHE_GAMME, MODELE_FICHE_GAMME),
    (FICHIER_GABARIT, MODELE_GABARIT),
    (FICHIER_GUIDE_NUAGE, MODELE_GUIDE_NUAGE),
];

/// Pose les modèles livrés dans `dossier` pour les adapter. Un fichier déjà présent est laissé
/// tel quel ; renvoie les noms des fichiers écrits.
pub fn copier_modeles(dossier: &Path) -> Result<Vec<&'static str>> {
    std::fs::create_dir_all(dossier)?;
    let mut ecrits = Vec::new();
    for (nom, contenu) in MODELES {
        let p = dossier.join(nom);
        if !p.exists() {
            std::fs::write(&p, contenu)?;
            ecrits.push(nom);
        }
    }
    Ok(ecrits)
}

/// Modèles du dossier qui diffèrent du modèle livré.
pub fn modeles_modifies(dossier: &Path) -> Vec<&'static str> {
    if dossier.as_os_str().is_empty() {
        return Vec::new();
    }
    let net = |t: &str| t.replace("\r\n", "\n");
    MODELES
        .iter()
        .filter(|(nom, contenu)| std::fs::read(dossier.join(nom)).is_ok_and(|o| net(&String::from_utf8_lossy(&o)) != net(contenu)))
        .map(|(nom, _)| *nom)
        .collect()
}

/// Remet le modèle livré. Le fichier modifié est gardé à côté, dans `<nom>.ancien` (puis
/// `.ancien2`...) ; renvoie son chemin.
pub fn retablir_modele(dossier: &Path, nom: &str) -> Result<PathBuf> {
    let Some((_, contenu)) = MODELES.iter().find(|(n, _)| *n == nom) else {
        return Err(Error::Modele(tf!("modèle inconnu : {nom}")));
    };
    let p = dossier.join(nom);
    let mut garde = dossier.join(format!("{nom}.ancien"));
    let mut i = 2;
    while garde.exists() {
        garde = dossier.join(format!("{nom}.ancien{i}"));
        i += 1;
    }
    std::fs::rename(&p, &garde)?;
    std::fs::write(&p, contenu)?;
    Ok(garde)
}

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("{}", tf!("modèle de fiche : {v0}", v0 = .0))]
    Modele(String),
    #[error("{}", tf!("fichier : {v0}", v0 = .0))]
    Io(#[from] std::io::Error),
}
pub type Result<T> = std::result::Result<T, Error>;

/// Format du papier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Papier {
    #[default]
    A4,
    A5,
    A6,
}

impl Papier {
    pub const TOUS: [Self; 3] = [Self::A4, Self::A5, Self::A6];

    pub fn libelle(self) -> &'static str {
        match self {
            Self::A4 => "A4",
            Self::A5 => "A5",
            Self::A6 => "A6",
        }
    }

    fn typst(self) -> &'static str {
        match self {
            Self::A4 => "a4",
            Self::A5 => "a5",
            Self::A6 => "a6",
        }
    }
}

/// Réglages des fiches (Options > Fiches et documents).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Reglages {
    /// Dossier des modèles personnels ; vide : modèles livrés.
    pub dossier_modeles: PathBuf,
    pub papier: Papier,
    pub paysage: bool,
    /// Enregistrer la fiche en PDF d'office à la création d'un outil.
    pub pdf_auto: bool,
    /// Dossier des fiches enregistrées d'office ; vide : Documents\MakerCraft\Fiches.
    pub dossier_pdf: PathBuf,
    /// Motif du nom de fichier : {T}, {perso}, {nom}, {date}.
    pub motif: String,
    /// Effacer le PDF temporaire de l'aperçu s'il n'a été ni enregistré ni imprimé.
    pub effacer_apercu: bool,
    /// QR code sur la fiche.
    pub qr: bool,
}

impl Default for Reglages {
    fn default() -> Self {
        Self {
            dossier_modeles: PathBuf::new(),
            papier: Papier::A5,
            paysage: true,
            pdf_auto: false,
            dossier_pdf: PathBuf::new(),
            motif: "T{T} - {nom}".to_owned(),
            effacer_apercu: true,
            qr: true,
        }
    }
}

impl Reglages {
    /// Dossier où ranger les fiches enregistrées d'office.
    pub fn dossier_fiches(&self) -> PathBuf {
        if !self.dossier_pdf.as_os_str().is_empty() {
            return self.dossier_pdf.clone();
        }
        let base = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map_or_else(|| PathBuf::from("."), PathBuf::from);
        base.join("Documents").join("MakerCraft").join("Fiches")
    }
}

/// Une cote de l'outil, telle qu'imprimée.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Cote {
    pub code: String,
    pub nom: String,
    pub valeur: String,
}

/// Données d'une fiche outil.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct FicheOutil {
    pub numero: u32,
    pub perso: String,
    pub nom: String,
    /// Forme de l'outil (« Fraise plate »...).
    pub forme: String,
    pub cotes: Vec<Cote>,
    /// Lignes libellé / valeur : référence, fournisseur, prix, pince, seuil...
    pub achat: Vec<(String, String)>,
    pub remarque: String,
    /// Date AAAA-MM-JJ.
    pub date: String,
}

/// Fiche compilée : PDF et pages de l'aperçu.
pub struct Document {
    pub pdf: Vec<u8>,
    pub pages: Vec<Page>,
}

/// Page de l'aperçu : pixels RGBA prémultipliés, ligne par ligne.
pub struct Page {
    pub largeur: u32,
    pub hauteur: u32,
    pub rgba: Vec<u8>,
}

/// Image jointe à la fiche (photo de l'outil).
pub struct Image {
    pub octets: Vec<u8>,
    /// Extension du fichier d'origine (png, jpg...), qui dit à Typst son format.
    pub ext: String,
}

/// Données d'une étiquette d'outil (50 x 25 mm).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Etiquette {
    pub numero: u32,
    pub perso: String,
    pub nom: String,
    /// Ø de coupe et de queue, déjà mis en forme (« Ø 3,175 · queue 3,175 »).
    pub cotes: String,
    /// « ER11 3,175 », ou vide.
    pub pince: String,
}

/// Données d'une fiche accessoire.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct FicheAccessoire {
    pub nom: String,
    pub famille: String,
    /// Lignes libellé / valeur : stock, référence, fournisseur, prix, seuil, Ø...
    pub lignes: Vec<(String, String)>,
    /// Outils du magasin qui s'en servent (« T4 Fraise plate... »).
    pub outils: Vec<String>,
    pub remarque: String,
    /// Date AAAA-MM-JJ.
    pub date: String,
}

/// Compile la fiche outil : modèle personnel s'il existe, sinon modèle livré.
pub fn fiche_outil(f: &FicheOutil, photo: Option<Image>, r: &Reglages, logiciel: &str) -> Result<Document> {
    compiler(FICHIER_FICHE_OUTIL, MODELE_FICHE_OUTIL, f, &texte_qr(f), photo, r, logiciel)
}

/// Compile l'étiquette d'un outil ; la taille de la page est celle du modèle (50 x 25 mm).
pub fn etiquette(e: &Etiquette, r: &Reglages, logiciel: &str) -> Result<Document> {
    let mut qr = format!("MakerCraft T{} {}", e.numero, e.nom);
    if !e.cotes.is_empty() {
        qr.push_str(&format!("\n{}", e.cotes));
    }
    compiler(FICHIER_ETIQUETTE, MODELE_ETIQUETTE, e, &qr, None, r, logiciel)
}

/// Compile le guide de connexion au Nuage. Il ne contient aucune donnée du poste ni du compte.
pub fn guide_nuage(date: &str, r: &Reglages, logiciel: &str) -> Result<Document> {
    compiler(FICHIER_GUIDE_NUAGE, MODELE_GUIDE_NUAGE, &serde_json::json!({ "date": date }), "", None, r, logiciel)
}

/// Compile la fiche d'un accessoire.
pub fn fiche_accessoire(a: &FicheAccessoire, photo: Option<Image>, r: &Reglages, logiciel: &str) -> Result<Document> {
    compiler(FICHIER_FICHE_ACCESSOIRE, MODELE_FICHE_ACCESSOIRE, a, &format!("MakerCraft {} : {}", a.famille, a.nom), photo, r, logiciel)
}

/// Une ligne de la fiche de gamme : un parcours.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct LigneGamme {
    pub ordre: u32,
    pub nom: String,
    pub genre: String,
    pub outil: String,
    pub profondeur: String,
    pub duree: String,
}

/// Données de la fiche de gamme d'un projet (t063) : brut, bridage, zéro, outils, parcours
/// dans l'ordre, durée et points de vigilance.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct FicheGamme {
    pub projet: String,
    pub machine: String,
    pub brut: String,
    pub matiere: String,
    pub zero: String,
    pub brides: Vec<String>,
    pub outils: Vec<String>,
    pub parcours: Vec<LigneGamme>,
    pub duree: String,
    /// Coût de revient en une ligne (t262) ; vide : pas de prix réglé, rien n'est imprimé.
    pub cout: String,
    pub vigilance: Vec<String>,
    /// Date AAAA-MM-JJ.
    pub date: String,
}

/// Compile la fiche de gamme ; `apercu` : image de la pièce usinée (simulation).
pub fn fiche_gamme(g: &FicheGamme, apercu: Option<Image>, r: &Reglages, logiciel: &str) -> Result<Document> {
    compiler(FICHIER_FICHE_GAMME, MODELE_FICHE_GAMME, g, &tf!("MakerCraft gamme : {}", g.projet), apercu, r, logiciel)
}

/// Un contour du gabarit papier : points en mm depuis le coin avant gauche du brut.
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct ContourGabarit {
    pub points: Vec<[f64; 2]>,
    pub ferme: bool,
}

/// Gabarit papier à l'échelle 1 (t270) : brut, contours et zéro pièce (mm, depuis le coin avant
/// gauche du brut).
#[derive(Debug, Clone, PartialEq, Default, Serialize)]
pub struct Gabarit {
    pub projet: String,
    pub brut: [f64; 2],
    pub zero: [f64; 2],
    pub contours: Vec<ContourGabarit>,
    /// Date AAAA-MM-JJ.
    pub date: String,
}

/// Compile le gabarit papier, sur autant de feuilles A4 que le brut en demande.
pub fn gabarit(g: &Gabarit, r: &Reglages, logiciel: &str) -> Result<Document> {
    compiler(FICHIER_GABARIT, MODELE_GABARIT, g, &tf!("MakerCraft gabarit : {}", g.projet), None, r, logiciel)
}

/// Compile un modèle (`livre`, ou le fichier `nom` du dossier des modèles) avec ses données.
fn compiler<D: Serialize>(nom: &str, livre: &str, d: &D, qr: &str, photo: Option<Image>, r: &Reglages, logiciel: &str) -> Result<Document> {
    let perso = (!r.dossier_modeles.as_os_str().is_empty()).then(|| r.dossier_modeles.join(nom)).filter(|p| p.is_file());
    let source = match &perso {
        Some(p) => std::fs::read_to_string(p)?,
        None => livre.to_owned(),
    };
    let mut donnees = serde_json::to_value(d).map_err(|e| Error::Modele(e.to_string()))?;
    if let Some(o) = donnees.as_object_mut() {
        o.insert("papier".into(), r.papier.typst().into());
        o.insert("paysage".into(), r.paysage.into());
        o.insert("qr".into(), r.qr.into());
        o.insert("photo".into(), photo.is_some().into());
        o.insert("photo_fichier".into(), photo.as_ref().map_or_else(String::new, |p| format!("photo.{}", p.ext.to_lowercase())).into());
        o.insert("logiciel".into(), logiciel.into());
        o.insert("langue".into(), makercraft_langue::code().into());
        let textes = makercraft_langue::fichier::textes_typst(&source).into_iter().map(|s| (s.clone(), makercraft_langue::t(&s).into())).collect();
        o.insert("textes".into(), serde_json::Value::Object(textes));
    }
    let mut binaires: Vec<(String, Vec<u8>)> = vec![("qr.svg".to_owned(), qr_svg(qr).unwrap_or_default().into_bytes())];
    if let Some(p) = photo {
        binaires.push((format!("photo.{}", p.ext.to_lowercase()), p.octets));
    }
    let mut b = TypstEngine::builder()
        .with_static_source_file_resolver([("fiche.typ", source.as_str())])
        .with_static_file_resolver(binaires.iter().map(|(n, o)| (n.as_str(), o.clone())))
        .fonts(polices_windows())
        .search_fonts_with(TypstKitFontOptions::new().include_system_fonts(false).include_embedded_fonts(true));
    if let Some(p) = perso.as_ref().and_then(|p| p.parent()) {
        b = b.with_file_system_resolver(p);
    }
    let engine = b.build();
    let mut inputs = Dict::new();
    inputs.insert("donnees".into(), donnees.to_string().into_value());
    let doc: PagedDocument = engine.compile_with_input("fiche.typ", inputs).output.map_err(|e| Error::Modele(e.to_string()))?;
    let pdf = typst_pdf::pdf(&doc, &typst_pdf::PdfOptions::default()).map_err(|e| Error::Modele(format!("{e:?}")))?;
    let pages = doc
        .pages
        .iter()
        .map(|p| {
            // un petit format (étiquette) est rendu plus fin pour rester net à l'écran
            let echelle = (1200.0 / p.frame.width().to_pt().max(1.0)).clamp(2.0, 6.0) as f32;
            let px = typst_render::render(p, echelle);
            Page { largeur: px.width(), hauteur: px.height(), rgba: px.data().to_vec() }
        })
        .collect();
    Ok(Document { pdf, pages })
}

/// Segoe UI (et son gras) de Windows, si présents : la fiche garde la police de l'interface.
fn polices_windows() -> Vec<Vec<u8>> {
    let dir = std::env::var_os("WINDIR").map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from).join("Fonts");
    ["segoeui.ttf", "seguisb.ttf", "segoeuib.ttf"].iter().filter_map(|f| std::fs::read(dir.join(f)).ok()).collect()
}

/// Texte du QR code : de quoi retrouver l'outil sans MakerCraft.
pub fn texte_qr(f: &FicheOutil) -> String {
    let mut t = format!("MakerCraft T{} {}", f.numero, f.nom);
    if !f.perso.is_empty() {
        t.push_str(&format!(" ({})", makercraft_langue::tf!("n° {}", f.perso)));
    }
    for c in &f.cotes {
        t.push_str(&format!("\n{} {}", c.code, c.valeur));
    }
    t
}

/// QR code en SVG (modules noirs sur fond blanc, marge de 2 modules).
pub fn qr_svg(texte: &str) -> Option<String> {
    let code = qrcode::QrCode::with_error_correction_level(texte.as_bytes(), qrcode::EcLevel::M).ok()?;
    let w = code.width();
    let marge = 2;
    let n = w + 2 * marge;
    let mut chemin = String::new();
    for (i, c) in code.to_colors().iter().enumerate() {
        if *c == qrcode::Color::Dark {
            chemin.push_str(&format!("M{} {}h1v1h-1z", i % w + marge, i / w + marge));
        }
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\" shape-rendering=\"crispEdges\"><rect width=\"{n}\" height=\"{n}\" fill=\"#fff\"/><path d=\"{chemin}\" fill=\"#000\"/></svg>"
    ))
}

/// Remplace les caractères interdits dans un nom de fichier.
pub fn nom_propre(t: &str) -> String {
    let propre: String = t.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    propre.trim().trim_end_matches('.').to_owned()
}

/// Nom de fichier tiré du motif ({T}, {perso}, {nom}, {date}), sans caractère interdit.
pub fn nom_fichier(motif: &str, f: &FicheOutil) -> String {
    let propre =
        nom_propre(&motif.replace("{T}", &f.numero.to_string()).replace("{perso}", &f.perso).replace("{nom}", &f.nom).replace("{date}", &f.date));
    if propre.is_empty() { format!("T{}", f.numero) } else { propre }
}

/// Enregistre le PDF dans `dossier` sous le nom du motif ; renvoie le chemin.
pub fn enregistrer(pdf: &[u8], dossier: &Path, motif: &str, f: &FicheOutil) -> Result<PathBuf> {
    std::fs::create_dir_all(dossier)?;
    let p = dossier.join(format!("{}.pdf", nom_fichier(motif, f)));
    std::fs::write(&p, pdf)?;
    Ok(p)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exemple() -> FicheOutil {
        FicheOutil {
            numero: 12,
            perso: "A-03".into(),
            nom: "Fraise plate 3,175 2 dents".into(),
            forme: "Fraise plate".into(),
            cotes: vec![Cote { code: "D1".into(), nom: "Ø de coupe".into(), valeur: "3,175 mm".into() }],
            achat: vec![("Fournisseur".into(), "Sorotec".into())],
            remarque: String::new(),
            date: "2026-12-06".into(),
        }
    }

    #[test]
    fn noms_de_fichier() {
        let f = exemple();
        assert_eq!(nom_fichier("T{T} - {nom}", &f), "T12 - Fraise plate 3,175 2 dents");
        assert_eq!(nom_fichier("{perso}/{date}?", &f), "A-03_2026-12-06_");
        assert_eq!(nom_fichier("", &f), "T12");
    }

    #[test]
    fn qr_et_fiche() {
        let svg = qr_svg("MakerCraft T12").unwrap_or_default();
        assert!(svg.starts_with("<svg") && svg.contains("h1v1h-1z"));
        assert!(texte_qr(&exemple()).contains("n° A-03"));
        let doc = match fiche_outil(&exemple(), None, &Reglages::default(), "MakerCraft essai") {
            Ok(d) => d,
            Err(e) => panic!("{e}"),
        };
        assert!(doc.pdf.starts_with(b"%PDF"));
        assert_eq!(doc.pages.len(), 1);
        let p = &doc.pages[0];
        assert_eq!(p.rgba.len(), (p.largeur * p.hauteur * 4) as usize);
        assert!(p.largeur > p.hauteur, "A5 à l'italienne");
    }

    #[test]
    fn etiquette_et_accessoire() {
        let r = Reglages::default();
        let e = Etiquette {
            numero: 12,
            perso: "A-03".into(),
            nom: "Fraise plate \"longue\" #3 à deux dents, revêtement TiAlN".into(),
            cotes: "Ø 3,175 · queue 3,175".into(),
            pince: "ER11 3,175".into(),
        };
        for qr in [true, false] {
            let doc = etiquette(&e, &Reglages { qr, ..r.clone() }, "MakerCraft essai").unwrap_or_else(|e| panic!("{e}"));
            assert_eq!(doc.pages.len(), 1, "l'étiquette tient sur une page");
            // 50 x 25 mm à 6 px par point
            let p = &doc.pages[0];
            assert!(p.largeur.abs_diff(850) <= 1 && p.hauteur.abs_diff(425) <= 1, "{} x {}", p.largeur, p.hauteur);
        }
        let a = FicheAccessoire {
            nom: "Pince ER11 5 mm".into(),
            famille: "Pinces ER11".into(),
            lignes: vec![("En stock".into(), "2".into())],
            outils: vec!["T4 Fraise plate".into()],
            remarque: "Achetée <en lot>".into(),
            date: "2026-12-12".into(),
        };
        let doc = fiche_accessoire(&a, None, &r, "MakerCraft essai").unwrap_or_else(|e| panic!("{e}"));
        assert!(doc.pdf.starts_with(b"%PDF"));
        assert_eq!(doc.pages.len(), 1);
        let g = FicheGamme {
            projet: "Planche".into(),
            machine: "CNC 3018".into(),
            brut: "120 x 50 x 20 mm".into(),
            matiere: "Contreplaqué".into(),
            zero: "coin avant gauche, dessus du brut".into(),
            brides: vec!["Bride 1 : X 0, Y 60".into()],
            outils: vec!["T1 Fraise plate 3,175".into()],
            parcours: vec![LigneGamme {
                ordre: 1,
                nom: "Poche".into(),
                genre: "Poche".into(),
                outil: "T1".into(),
                profondeur: "3 mm".into(),
                duree: "4 min".into(),
            }],
            duree: "4 min".into(),
            cout: "7,00 €".into(),
            vigilance: vec!["Vérifier les brides".into()],
            date: "2026-12-19".into(),
        };
        let doc = fiche_gamme(&g, None, &Reglages { papier: Papier::A4, paysage: false, ..r.clone() }, "MakerCraft essai")
            .unwrap_or_else(|e| panic!("{e}"));
        assert!(doc.pdf.starts_with(b"%PDF"));
    }

    #[test]
    fn gabarit_sur_plusieurs_feuilles() {
        let carre = ContourGabarit { points: vec![[10.0, 10.0], [290.0, 10.0], [290.0, 140.0], [10.0, 140.0]], ferme: true };
        let g = Gabarit { projet: "Plaque".into(), brut: [300.0, 150.0], zero: [0.0, 0.0], contours: vec![carre], date: "2026-12-20".into() };
        let doc = gabarit(&g, &Reglages::default(), "MakerCraft essai").unwrap_or_else(|e| panic!("{e}"));
        assert!(doc.pdf.starts_with(b"%PDF"));
        assert_eq!(doc.pages.len(), 2, "300 mm de large : deux feuilles A4");
    }

    #[test]
    fn guide_du_nuage_sur_une_page() {
        let doc = guide_nuage("2026-12-23", &Reglages::default(), "MakerCraft essai").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(doc.pages.len(), 1);
        if let Some(p) = std::env::var_os("MC_PDF") {
            std::fs::write(p, &doc.pdf).unwrap_or_else(|e| panic!("{e}"));
        }
    }

    #[test]
    fn modeles_personnels() {
        let d = std::env::temp_dir().join(format!("mc-fiches-modeles-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let ok = |r: Result<Vec<&'static str>>| r.unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(ok(copier_modeles(&d)).len(), MODELES.len());
        assert!(modeles_modifies(&d).is_empty());
        let p = d.join(FICHIER_ETIQUETTE);
        std::fs::write(&p, "#set page(width: 30mm, height: 20mm)\nessai").unwrap_or_else(|e| panic!("{e}"));
        // un modèle modifié n'est jamais écrasé par la copie, et il sert à la compilation
        assert!(ok(copier_modeles(&d)).is_empty());
        assert_eq!(modeles_modifies(&d), [FICHIER_ETIQUETTE]);
        let r = Reglages { dossier_modeles: d.clone(), ..Reglages::default() };
        let doc = etiquette(&Etiquette::default(), &r, "").unwrap_or_else(|e| panic!("{e}"));
        assert!(doc.pages[0].largeur.abs_diff(510) <= 1, "30 mm à 6 px par point");
        let garde = retablir_modele(&d, FICHIER_ETIQUETTE).unwrap_or_else(|e| panic!("{e}"));
        assert!(garde.is_file() && modeles_modifies(&d).is_empty());
        assert!(retablir_modele(&d, "inconnu.typ").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }
}
