//! Mot de passe du prof.
//!
//! Le mot de passe n'est écrit nulle part, même haché : il sert à retrouver la clé des données de
//! la classe, tirée au hasard et rangée chiffrée. Un mauvais mot de passe ne l'ouvre pas, et c'est
//! cette vérification qui donne ou refuse l'accès. Changer de mot de passe garde les données.
//!
//! Le fichier `classe.json` est posé dans `%ProgramData%\FeBe\MakerCraft` : un élève connecté avec
//! sa propre session Windows peut le lire, pas le modifier ni l'effacer. L'administrateur du poste
//! peut le supprimer, ce qui réinitialise l'accès et rend l'ancien journal illisible.

use std::path::{Path, PathBuf};
use std::time::Duration;

use makercraft_langue::{t, tf};
use aes_gcm::aead::{Aead, AeadCore, OsRng, rand_core::RngCore};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use sha2::Sha256;

pub const FICHIER: &str = "classe.json";
/// Longueur minimale demandée au prof.
pub const LONGUEUR_MIN: usize = 8;
const TOURS: u32 = 600_000;
const NONCE: usize = 12;

/// Clé des données de la classe, connue seulement une fois le mot de passe donné.
#[derive(Clone, PartialEq)]
pub struct Cle([u8; 32]);

impl std::fmt::Debug for Cle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Cle(..)")
    }
}

fn chiffrer_avec(cle: &[u8; 32], clair: &[u8]) -> Result<Vec<u8>, String> {
    let n = Aes256Gcm::generate_nonce(&mut OsRng);
    let c = Aes256Gcm::new(cle.into()).encrypt(&n, clair).map_err(|_| t!("chiffrement impossible").to_owned())?;
    Ok([n.as_slice(), &c].concat())
}

fn dechiffrer_avec(cle: &[u8; 32], b: &[u8]) -> Option<Vec<u8>> {
    let (n, c) = b.split_at_checked(NONCE)?;
    Aes256Gcm::new(cle.into()).decrypt(Nonce::from_slice(n), c).ok()
}

impl Cle {
    /// Contenu chiffré, en texte (base64), à écrire tel quel dans un fichier.
    pub fn chiffrer(&self, clair: &[u8]) -> Result<String, String> {
        chiffrer_avec(&self.0, clair).map(|b| STANDARD.encode(b))
    }

    pub fn dechiffrer(&self, texte: &str) -> Option<Vec<u8>> {
        dechiffrer_avec(&self.0, &STANDARD.decode(texte.trim()).ok()?)
    }

    /// Lit un fichier JSON chiffré ; `None` s'il n'existe pas.
    pub fn lire<T: serde::de::DeserializeOwned>(&self, f: &Path) -> Result<Option<T>, String> {
        let t = match std::fs::read_to_string(f) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(format!("{} : {e}", f.display())),
        };
        let b = self.dechiffrer(&t).ok_or_else(|| tf!("{} a été écrit avec une autre clé", f.display()))?;
        serde_json::from_slice(&b).map(Some).map_err(|e| format!("{} : {e}", f.display()))
    }

    pub fn ecrire<T: Serialize>(&self, f: &Path, v: &T) -> Result<(), String> {
        let t = self.chiffrer(&serde_json::to_vec(v).map_err(|e| e.to_string())?)?;
        remplacer(f, t.as_bytes())
    }
}

/// Écrit à côté puis renomme : une coupure ne laisse pas un fichier à moitié écrit.
pub(crate) fn remplacer(f: &Path, contenu: &[u8]) -> Result<(), String> {
    let e = |e: std::io::Error| format!("{} : {e}", f.display());
    if let Some(d) = f.parent() {
        std::fs::create_dir_all(d).map_err(e)?;
    }
    let mut provisoire = f.as_os_str().to_owned();
    provisoire.push(".tmp");
    std::fs::write(&provisoire, contenu).map_err(e)?;
    std::fs::rename(&provisoire, f).map_err(e)
}

/// Contenu de `classe.json`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Acces {
    pub format: u32,
    tours: u32,
    sel: String,
    cle: String,
    /// Retour au mode élève après ce temps sans toucher ni la souris ni le clavier (0 : jamais).
    pub inactivite_min: u32,
    /// Lien de partage « dépôt seul » où les élèves remettent leur travail (vide : aucun).
    #[serde(default)]
    pub lien_depot: String,
    /// Dossier commun où les élèves remettent leur travail (vide : aucun).
    #[serde(default)]
    pub dossier_depot: String,
    /// Dossier commun des modèles de projets et de parcours préparés par le prof (vide : aucun).
    #[serde(default)]
    pub dossier_modeles: String,
    /// La même session Windows sert à toute la classe : l'élève donne son nom en remettant.
    #[serde(default)]
    pub session_commune: bool,
    /// Élèves montrés sur ce poste pour cocher son nom et ses coéquipiers (vide : saisie libre).
    #[serde(default)]
    pub liste: crate::eleves::Liste,
    /// Poste rendu au mode maker : la protection est en attente, la clé, la liste et le journal
    /// sont gardés.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub suspendu: bool,
}

fn cle_du_mot(mot: &str, sel: &[u8], tours: u32) -> [u8; 32] {
    pbkdf2::pbkdf2_hmac_array::<Sha256, 32>(mot.as_bytes(), sel, tours)
}

/// Le mot de passe convient ; sinon, ce qui ne va pas.
pub fn verifier_mot(mot: &str) -> Result<(), String> {
    if mot.chars().count() < LONGUEUR_MIN {
        return Err(tf!("{LONGUEUR_MIN} caractères au moins"));
    }
    if mot.chars().all(|c| mot.starts_with(c)) {
        return Err(t!("un seul caractère répété se devine trop vite").into());
    }
    Ok(())
}

impl Acces {
    pub fn creer(mot: &str) -> Result<(Self, Cle), String> {
        Self::creer_avec(mot, TOURS)
    }

    fn creer_avec(mot: &str, tours: u32) -> Result<(Self, Cle), String> {
        let mut k = [0u8; 32];
        OsRng.fill_bytes(&mut k);
        let mut a = Self {
            format: 1,
            tours,
            sel: String::new(),
            cle: String::new(),
            inactivite_min: 10,
            lien_depot: String::new(),
            dossier_depot: String::new(),
            dossier_modeles: String::new(),
            session_commune: false,
            liste: crate::eleves::Liste::default(),
            suspendu: false,
        };
        let cle = Cle(k);
        a.changer_mot(mot, &cle)?;
        Ok((a, cle))
    }

    /// Nouveau mot de passe, mêmes données.
    pub fn changer_mot(&mut self, mot: &str, cle: &Cle) -> Result<(), String> {
        verifier_mot(mot)?;
        let mut sel = [0u8; 16];
        OsRng.fill_bytes(&mut sel);
        self.cle = STANDARD.encode(chiffrer_avec(&cle_du_mot(mot, &sel, self.tours), &cle.0)?);
        self.sel = STANDARD.encode(sel);
        Ok(())
    }

    /// Clé des données si le mot de passe est le bon. Prend un temps sensible, voulu.
    pub fn ouvrir(&self, mot: &str) -> Option<Cle> {
        let sel = STANDARD.decode(&self.sel).ok()?;
        let b = dechiffrer_avec(&cle_du_mot(mot, &sel, self.tours), &STANDARD.decode(&self.cle).ok()?)?;
        Some(Cle(b.try_into().ok()?))
    }

    pub fn lire(f: &Path) -> Result<Option<Self>, String> {
        match std::fs::read_to_string(f) {
            Ok(t) => {
                let a: Self = serde_json::from_str(&t).map_err(|e| tf!("{} illisible : {e}", f.display()))?;
                // un nombre de tours démesuré figerait l'ouverture
                if a.format != 1 || !(1..=10_000_000).contains(&a.tours) {
                    return Err(tf!("{} vient d'une autre version de MakerCraft", f.display()));
                }
                Ok(Some(a))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!("{} : {e}", f.display())),
        }
    }

    pub fn ecrire(&self, f: &Path) -> Result<(), String> {
        remplacer(f, serde_json::to_string_pretty(self).map_err(|e| e.to_string())?.as_bytes())
    }

    /// Où les élèves remettent leur travail : le lien d'abord, sinon le dossier commun.
    pub fn remise(&self) -> Option<crate::stockage::Remise> {
        use crate::stockage::Remise;
        match (self.lien_depot.trim(), self.dossier_depot.trim()) {
            ("", "") => None,
            ("", d) => Some(Remise::Dossier(d.into())),
            (l, _) => Some(Remise::Lien(l.to_owned())),
        }
    }

    /// Durée d'inactivité, si le retour automatique est demandé.
    pub fn inactivite(&self) -> Option<Duration> {
        (self.inactivite_min > 0).then(|| Duration::from_secs(u64::from(self.inactivite_min) * 60))
    }
}

/// Dossier commun à toutes les sessions du poste.
pub fn dossier_du_poste() -> PathBuf {
    std::env::var_os("ProgramData").map_or_else(|| PathBuf::from("/etc"), PathBuf::from).join("FeBe").join("MakerCraft")
}

/// Échecs de mot de passe : trois essais libres, puis une attente qui double jusqu'à un quart d'heure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Essais {
    pub echecs: u32,
    /// Instant du dernier échec (secondes depuis 1970).
    pub dernier: u64,
}

impl Essais {
    pub fn attente(&self) -> u64 {
        match self.echecs {
            0..=2 => 0,
            n => (5u64 << (n - 3).min(8)).min(900),
        }
    }

    /// Secondes à attendre avant le prochain essai. Une horloge reculée ne libère pas l'accès.
    pub fn reste(&self, maintenant: u64) -> u64 {
        if maintenant < self.dernier { self.attente() } else { (self.dernier + self.attente()).saturating_sub(maintenant) }
    }

    pub fn echec(&mut self, maintenant: u64) {
        self.echecs = self.echecs.saturating_add(1);
        self.dernier = maintenant;
    }

    pub fn reussite(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
pub(crate) fn acces_d_essai(mot: &str) -> (Acces, Cle) {
    Acces::creer_avec(mot, 10).unwrap_or_else(|e| panic!("{e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_password_opens_the_key_and_is_never_written() {
        let (a, cle) = acces_d_essai("copeaux-2026");
        assert_eq!(a.ouvrir("copeaux-2026"), Some(cle));
        assert_eq!(a.ouvrir("copeaux-2025"), None);
        let t = serde_json::to_string(&a).unwrap_or_default();
        assert!(!t.contains("copeaux"));
        // deux créations avec le même mot de passe n'ont rien en commun
        assert_ne!(acces_d_essai("copeaux-2026").0.sel, a.sel);
    }

    #[test]
    fn changing_the_password_keeps_the_data() {
        let (mut a, cle) = acces_d_essai("copeaux-2026");
        let c = cle.chiffrer(b"liste").unwrap_or_default();
        a.changer_mot("martyr-neuf", &cle).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(a.ouvrir("copeaux-2026"), None);
        let k = a.ouvrir("martyr-neuf").unwrap_or_else(|| panic!("mot de passe refusé"));
        assert_eq!(k.dechiffrer(&c).as_deref(), Some(b"liste".as_slice()));
        assert!(a.changer_mot("court", &cle).is_err() && a.changer_mot("aaaaaaaaaa", &cle).is_err());
    }

    #[test]
    fn a_modified_secret_is_refused() {
        let (_, cle) = acces_d_essai("copeaux-2026");
        let c = cle.chiffrer(b"liste").unwrap_or_default();
        let mut b = STANDARD.decode(&c).unwrap_or_default();
        if let Some(x) = b.last_mut() {
            *x ^= 1;
        }
        assert_eq!(cle.dechiffrer(&STANDARD.encode(b)), None);
        assert_eq!(cle.dechiffrer("abc"), None);
    }

    #[test]
    fn delays_grow_after_three_failures() {
        let mut e = Essais::default();
        for t in 0..3 {
            assert_eq!(e.reste(t), 0);
            e.echec(t);
        }
        assert_eq!(e.reste(2), 5);
        assert_eq!(e.reste(7), 0);
        e.echec(7);
        assert_eq!(e.reste(7), 10);
        assert_eq!(e.reste(1), 10);
        for _ in 0..40 {
            e.echec(100);
        }
        assert_eq!(e.reste(100), 900);
        e.reussite();
        assert_eq!(e.reste(100), 0);
    }

    #[test]
    fn the_file_round_trips() {
        let d = std::env::temp_dir().join(format!("mc-classe-acces-{}", std::process::id()));
        let f = d.join(FICHIER);
        assert_eq!(Acces::lire(&f), Ok(None));
        let (a, cle) = acces_d_essai("copeaux-2026");
        a.ecrire(&f).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(Acces::lire(&f), Ok(Some(a)));
        let g = d.join("x.mcc");
        cle.ecrire(&g, &vec![1, 2]).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(cle.lire::<Vec<i32>>(&g), Ok(Some(vec![1, 2])));
        assert!(acces_d_essai("copeaux-2026").1.lire::<Vec<i32>>(&g).is_err());
        let _ = std::fs::remove_dir_all(d);
    }
}
