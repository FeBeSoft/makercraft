//! Fiches imprimables de MakerCraft : fiche outil (assistant de réception, fiche de l'atelier
//! Outils), puis fiche accessoire et étiquettes.
//!
//! Le moteur est Typst, embarqué comme bibliothèque (crate `typst-as-lib`, Apache-2.0) : une
//! fiche est un modèle `.typ` qui reçoit ses données en JSON (`sys.inputs.donnees`). Un modèle
//! par défaut est livré dans l'exécutable ; un modèle du même nom posé dans le dossier des
//! modèles (Options > Fiches et documents) le remplace, et peut charger ses propres images.
//! La compilation donne directement le PDF et les images de l'aperçu, sans navigateur.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use typst::foundations::{Dict, IntoValue};
use typst_as_lib::TypstEngine;
use typst_as_lib::typst_kit_options::TypstKitFontOptions;
use typst::layout::PagedDocument;

/// Modèle livré de la fiche outil.
pub const MODELE_FICHE_OUTIL: &str = include_str!("../modeles/fiche-outil.typ");
/// Nom de fichier du modèle de fiche outil dans le dossier des modèles.
pub const FICHIER_FICHE_OUTIL: &str = "fiche-outil.typ";

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("modèle de fiche : {0}")]
    Modele(String),
    #[error("fichier : {0}")]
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
        Self { dossier_modeles: PathBuf::new(), papier: Papier::A5, paysage: true, pdf_auto: false, dossier_pdf: PathBuf::new(), motif: "T{T} - {nom}".to_owned(), effacer_apercu: true, qr: true }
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

/// Compile la fiche outil : modèle personnel s'il existe, sinon modèle livré.
pub fn fiche_outil(f: &FicheOutil, photo: Option<Image>, r: &Reglages, logiciel: &str) -> Result<Document> {
    let perso = (!r.dossier_modeles.as_os_str().is_empty()).then(|| r.dossier_modeles.join(FICHIER_FICHE_OUTIL)).filter(|p| p.is_file());
    let source = match &perso {
        Some(p) => std::fs::read_to_string(p)?,
        None => MODELE_FICHE_OUTIL.to_owned(),
    };
    let mut donnees = serde_json::to_value(f).map_err(|e| Error::Modele(e.to_string()))?;
    if let Some(o) = donnees.as_object_mut() {
        o.insert("papier".into(), r.papier.typst().into());
        o.insert("paysage".into(), r.paysage.into());
        o.insert("qr".into(), r.qr.into());
        o.insert("photo".into(), photo.is_some().into());
        o.insert("photo_fichier".into(), photo.as_ref().map_or_else(String::new, |p| format!("photo.{}", p.ext.to_lowercase())).into());
        o.insert("logiciel".into(), logiciel.into());
        o.insert("achat".into(), serde_json::Value::Array(f.achat.iter().map(|(k, v)| serde_json::json!([k, v])).collect()));
    }
    let qr = qr_svg(&texte_qr(f)).unwrap_or_default();
    let mut binaires: Vec<(String, Vec<u8>)> = vec![("qr.svg".to_owned(), qr.into_bytes())];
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
            let px = typst_render::render(p, 2.0);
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
        t.push_str(&format!(" (n° {})", f.perso));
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
    Some(format!("<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {n} {n}\" shape-rendering=\"crispEdges\"><rect width=\"{n}\" height=\"{n}\" fill=\"#fff\"/><path d=\"{chemin}\" fill=\"#000\"/></svg>"))
}

/// Nom de fichier tiré du motif ({T}, {perso}, {nom}, {date}), sans caractère interdit.
pub fn nom_fichier(motif: &str, f: &FicheOutil) -> String {
    let t = motif.replace("{T}", &f.numero.to_string()).replace("{perso}", &f.perso).replace("{nom}", &f.nom).replace("{date}", &f.date);
    let propre: String = t.chars().map(|c| if "<>:\"/\\|?*".contains(c) || c.is_control() { '_' } else { c }).collect();
    let propre = propre.trim().trim_end_matches('.').to_owned();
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
}
