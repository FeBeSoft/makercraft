//! Préférences de l'utilisateur, enregistrées en JSON dans
//! `%APPDATA%\FeBe\MakerCraft\preferences.json` (ou `~/.config/FeBe/MakerCraft` ailleurs).

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use makercraft_langue::monnaie::{self, Monnaie};
use makercraft_langue::t;
use serde::{Deserialize, Serialize};

use crate::ateliers::machines::equip::Equipment;

/// Nombre de fichiers récents gardés.
pub const MAX_RECENTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Units {
    #[default]
    Mm,
    Inch,
}

impl Units {
    pub fn label(self) -> &'static str {
        match self {
            Self::Mm => "mm",
            Self::Inch => t!("pouce"),
        }
    }
}

/// Monnaie des prix : celle de Windows, une de la liste ou un symbole saisi. Aucun prix déjà
/// enregistré n'est converti.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReglageMonnaie {
    /// `auto`, `autre` ou un code de `monnaie::LISTE`.
    pub choix: String,
    /// Symbole saisi (choix `autre`).
    pub symbole: String,
    /// Symbole devant le montant ; `None` : l'usage de la monnaie.
    pub avant: Option<bool>,
    /// Décimales ; `None` : l'usage de la monnaie.
    pub decimales: Option<u8>,
}

impl Default for ReglageMonnaie {
    fn default() -> Self {
        Self { choix: monnaie::AUTO.to_owned(), symbole: String::new(), avant: None, decimales: None }
    }
}

impl ReglageMonnaie {
    pub fn monnaie(&self) -> Monnaie {
        let mut m = if self.choix == monnaie::AUTRE {
            Monnaie { symbole: self.symbole.trim().to_owned(), ..Monnaie::default() }
        } else {
            Monnaie::de_code(&self.choix).unwrap_or_else(Monnaie::du_systeme)
        };
        if let Some(a) = self.avant {
            m.avant = a;
        }
        if let Some(d) = self.decimales {
            m.decimales = d.min(monnaie::DECIMALES_MAX);
        }
        m
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ThemeChoice {
    Light,
    #[default]
    Dark,
}

/// Mode d'utilisation : maker (seul à l'atelier), prof ou élève (en classe).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Mode {
    #[default]
    Maker,
    Prof,
    Eleve,
}

impl Mode {
    pub fn label(self) -> &'static str {
        match self {
            Self::Maker => t!("maker"),
            Self::Prof => t!("prof"),
            Self::Eleve => t!("élève"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Prefs {
    /// Mode d'utilisation (choix dans les Options à venir, t100 ; maker par défaut).
    pub mode: Mode,
    /// Équipements déclarés par machine (identifiant du profil de la banque).
    pub equipment: BTreeMap<String, Equipment>,
    /// Langue de l'interface : `auto` (celle de Windows) ou le code d'un fichier de langue.
    pub langue: String,
    pub units: Units,
    pub monnaie: ReglageMonnaie,
    /// Gestes des vues 3D et molette (t415).
    #[serde(rename = "souris_3d")]
    pub souris: crate::souris::Souris,
    pub theme: ThemeChoice,
    /// Fichiers ouverts récemment, le plus récent d'abord.
    pub recents: Vec<PathBuf>,
    /// Dossiers utilisés récemment (ouverture et export), le plus récent d'abord.
    pub recent_dirs: Vec<PathBuf>,
    /// Dernier port série et vitesse utilisés.
    pub port: String,
    pub baud: u32,
    /// Écran d'ouverture (nouveau, ouvrir, fichiers récents) au démarrage.
    pub accueil: bool,
    /// Rouvrir au démarrage l'atelier utilisé en dernier.
    pub remember_atelier: bool,
    /// Identifiant du dernier atelier (voir `Atelier::id`).
    pub last_atelier: String,
    /// Dessin : commandes de CadCraft tapées dans la ligne de commande.
    pub cadcraft_commands: bool,
    /// Dessin : marquer l'origine (zéro pièce) dans la vue 2D et dans la vue 3D.
    pub origin_2d: bool,
    pub origin_3d: bool,
    /// Projets : garder le G-code dans le .mkc, signalé « périmé » si les parcours changent (t150).
    pub keep_gcode: bool,
    /// Version que l'utilisateur a choisi de passer (« Mettre à jour »).
    pub skipped_version: String,
    /// Vérifier les mises à jour au démarrage (accord de l'utilisateur : non par défaut).
    pub check_updates: bool,
    /// Menu « Extensions » dans la barre de titre (outil de test des commandes, caché par défaut).
    pub extensions_menu: bool,
    /// Dernière variante utilisée de chaque commande du ruban (bouton -> variante).
    pub ribbon_variants: BTreeMap<String, String>,
    /// Assistants : fond, aide, mémoire des valeurs, prix HT, accessoire absent, seuil.
    pub assistants: makercraft_assistant_ui::Reglages,
    /// IA de préremplissage (réception d'outil) ; la clé est dans le coffre de Windows.
    pub ia: makercraft_assistant_reception::ia::ReglagesIa,
    /// Fiches et documents PDF (modèles Typst, papier, enregistrement automatique, QR).
    pub fiches: makercraft_fiches::Reglages,
    /// Valeurs retenues de la dernière réception d'outil.
    pub memoire_reception: makercraft_assistant_reception::Memoire,
    /// Atelier Outils : fiche outil compacte (variante B) au lieu de la fiche complète.
    pub fiche_compacte: bool,
    /// Aide contextuelle à gauche de l'atelier (t166), activée d'origine.
    pub aide_contextuelle: bool,
    /// Format des programmes écrits, par machine (t088).
    pub sorties: crate::ateliers::cnc::Sorties,
    /// Machines dont le G-code s'écrit en pouces (G20), en mm (G21) pour les autres (t195).
    pub sorties_pouces: std::collections::BTreeSet<String>,
    /// Machines dont les courbes s'écrivent en petits segments, avec leur finesse (mm) ; arcs G2 / G3
    /// pour les autres (t376).
    pub sorties_segments: std::collections::BTreeMap<String, f64>,
    /// Fraiseuse Isel à carte IMC4 : port, axes et vitesses (t089).
    pub isel: crate::ateliers::machines::isel::Reglages,
    /// Dossier commun de l'établissement où chercher les modules (Interface Charly) ; vide : aucun.
    pub dossier_modules: String,
    /// Aucune partie prof ni élève dans l'interface (t102), coché d'office.
    pub maker_seul: bool,
    /// Espace de rangement des projets : dossier synchronisé ou WebDAV.
    pub espace: crate::espace::ReglagesEspace,
    /// Durée de conservation du journal de la classe (années).
    pub journal_ans: u32,
    /// Rubriques dont l'aide contextuelle est masquée (« Je maîtrise »), par utilisateur Windows.
    pub aide_maitrisee: std::collections::BTreeSet<String>,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            mode: Mode::Maker,
            equipment: BTreeMap::new(),
            langue: makercraft_langue::AUTO.to_owned(),
            units: Units::Mm,
            monnaie: Default::default(),
            souris: Default::default(),
            theme: ThemeChoice::Dark,
            recents: Vec::new(),
            recent_dirs: Vec::new(),
            port: String::new(),
            baud: 115_200,
            accueil: true,
            remember_atelier: true,
            last_atelier: String::new(),
            cadcraft_commands: true,
            origin_2d: true,
            origin_3d: true,
            keep_gcode: false,
            skipped_version: String::new(),
            check_updates: false,
            extensions_menu: false,
            ribbon_variants: BTreeMap::new(),
            assistants: Default::default(),
            ia: Default::default(),
            fiches: Default::default(),
            memoire_reception: Default::default(),
            fiche_compacte: false,
            aide_contextuelle: true,
            sorties: Default::default(),
            sorties_pouces: Default::default(),
            sorties_segments: Default::default(),
            isel: Default::default(),
            dossier_modules: String::new(),
            maker_seul: true,
            espace: Default::default(),
            journal_ans: makercraft_classe::journal::ANNEES,
            aide_maitrisee: Default::default(),
        }
    }
}

fn push_front(list: &mut Vec<PathBuf>, p: &Path) {
    list.retain(|q| q != p);
    list.insert(0, p.to_path_buf());
    list.truncate(MAX_RECENTS);
}

impl Prefs {
    pub fn add_recent(&mut self, file: &Path) {
        push_front(&mut self.recents, file);
        if let Some(dir) = file.parent() {
            self.add_recent_dir(dir);
        }
    }

    /// Retire un fichier de la liste des récents ; le fichier lui-même n'est pas touché.
    pub fn oublier(&mut self, file: &Path) {
        self.recents.retain(|r| r != file);
    }

    pub fn add_recent_dir(&mut self, dir: &Path) {
        push_front(&mut self.recent_dirs, dir);
    }

    /// Dossier proposé par défaut dans les fenêtres d'ouverture.
    pub fn start_dir(&self) -> Option<&Path> {
        self.recent_dirs.iter().find(|d| d.is_dir()).map(PathBuf::as_path)
    }

    /// Affiche la langue choisie. À faire avant de construire un texte.
    pub fn activer_langue(&self) {
        makercraft_langue::activer(&self.langue, sys_locale::get_locale().as_deref(), &makercraft_langue::dossiers(&Self::dir()));
    }

    /// Saisie et affichage en mm ou en pouces.
    pub fn activer_unites(&self) {
        makercraft_langue::unites::activer(self.units == Units::Inch);
    }

    /// Affiche les prix dans la monnaie choisie.
    pub fn activer_monnaie(&self) {
        monnaie::activer(self.monnaie.monnaie());
    }

    /// Gestes des vues 3D et sens de la molette.
    pub fn activer_souris(&self) {
        crate::souris::activer(self.souris);
    }

    pub fn dir() -> PathBuf {
        // les tests ne touchent pas aux données de l'utilisateur
        if cfg!(test) {
            return std::env::temp_dir().join(format!("makercraft-tests-{}", std::process::id()));
        }
        let base = std::env::var_os("APPDATA").map(PathBuf::from).or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config")));
        base.unwrap_or_else(|| PathBuf::from(".")).join("FeBe").join("MakerCraft")
    }

    fn file() -> PathBuf {
        Self::dir().join("preferences.json")
    }

    /// Lit les préférences ; valeurs par défaut si le fichier manque ou est illisible.
    pub fn load() -> Self {
        std::fs::read_to_string(Self::file()).ok().and_then(|t| Self::lire(&t)).unwrap_or_default()
    }

    fn lire(t: &str) -> Option<Self> {
        let v: serde_json::Value = serde_json::from_str(t).ok()?;
        let dit = v.get("maker_seul").is_some();
        let mut p: Self = serde_json::from_value(v).ok()?;
        if !dit {
            // réglages d'avant cette option : un poste en mode prof ou élève y reste
            p.maker_seul = p.mode == Mode::Maker;
        }
        Some(p)
    }

    pub fn save(&self) -> Result<(), String> {
        let dir = Self::dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("{} : {e}", dir.display()))?;
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(Self::file(), text).map_err(|e| format!("{} : {e}", Self::file().display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recents_are_unique_and_bounded() {
        let mut p = Prefs::default();
        for i in 0..12 {
            p.add_recent(Path::new(&format!("C:/a/f{i}.c2d")));
        }
        p.add_recent(Path::new("C:/a/f5.c2d"));
        assert_eq!(p.recents.len(), MAX_RECENTS);
        assert_eq!(p.recents[0], PathBuf::from("C:/a/f5.c2d"));
        assert_eq!(p.recents.iter().filter(|r| r.as_path() == Path::new("C:/a/f5.c2d")).count(), 1);
        assert_eq!(p.recent_dirs, vec![PathBuf::from("C:/a")]);
    }

    #[test]
    fn monnaie_choisie_puis_reglee() {
        let r = |choix: &str, avant, decimales| ReglageMonnaie { choix: choix.into(), symbole: " CFP ".into(), avant, decimales }.monnaie().ecrire(8.5);
        assert_eq!(r("USD", None, None), "$8,50");
        assert_eq!(r("EUR", Some(true), Some(0)), "€ 8");
        assert_eq!(r(monnaie::AUTRE, None, None), "8,50 CFP");
        assert_eq!(ReglageMonnaie::default().choix, monnaie::AUTO);
    }

    #[test]
    fn json_roundtrip_and_defaults() {
        let mut p = Prefs { units: Units::Inch, theme: ThemeChoice::Light, ..Prefs::default() };
        p.add_recent(Path::new("C:/x/y.dxf"));
        let t = serde_json::to_string(&p).unwrap_or_default();
        let back: Prefs = serde_json::from_str(&t).unwrap_or_default();
        assert_eq!(back, p);
        // champ manquant : valeur par défaut
        let partial: Prefs = serde_json::from_str(r#"{"units":"Inch"}"#).unwrap_or_default();
        assert_eq!(partial.units, Units::Inch);
        assert_eq!(partial.baud, 115_200);
        assert_eq!(partial.theme, ThemeChoice::Dark, "thème sombre par défaut");
        // « Maker seulement » : d'office, sauf choix contraire ou poste déjà en classe
        let seul = |t: &str| Prefs::lire(t).map(|p| (p.mode, p.maker_seul));
        assert!(Prefs::default().maker_seul);
        assert_eq!(seul("{}"), Some((Mode::Maker, true)));
        assert_eq!(seul(r#"{"maker_seul":false}"#), Some((Mode::Maker, false)));
        assert_eq!(seul(r#"{"mode":"Prof"}"#), Some((Mode::Prof, false)));
    }
}
