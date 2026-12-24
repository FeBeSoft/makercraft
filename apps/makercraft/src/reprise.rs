//! Enregistrement automatique et reprise après un plantage (t006).
//!
//! Toutes les 2 minutes, un projet modifié est copié à deux endroits :
//! - `%LOCALAPPDATA%\FeBe\MakerCraft\reprise\projet-en-cours.mkc`, hors des dossiers
//!   synchronisés, même pour un projet jamais enregistré ;
//! - `~$nom.mkc` à côté d'un projet déjà enregistré (double sécurité, demandée le 05/12/2026).
//!
//! Les deux copies sont effacées à chaque enregistrement et à la fermeture normale. Il n'en
//! reste donc qu'après un plantage : MakerCraft les propose au démarrage ou à l'ouverture du
//! projet. Pour les outils de synchronisation (Nextcloud...), ignorer les fichiers `~*.mkc`.

use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use makercraft_langue::{t, tf};
use serde::{Deserialize, Serialize};

/// Intervalle entre deux copies d'un projet modifié.
pub const INTERVAL: Duration = Duration::from_secs(120);

const COPY: &str = "projet-en-cours.mkc";
const INFO: &str = "projet-en-cours.json";

/// Dossier des copies locales.
pub fn dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(|| crate::prefs::Prefs::dir().join("reprise"), |d| PathBuf::from(d).join("FeBe").join("MakerCraft").join("reprise"))
}

/// Copie posée à côté du projet : `~$nom.mkc`.
pub fn side_copy(project: &Path) -> Option<PathBuf> {
    let name = project.file_name()?.to_string_lossy().into_owned();
    Some(project.with_file_name(format!("~${name}")))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct Info {
    /// Projet d'origine (absent : jamais enregistré).
    original: Option<PathBuf>,
}

/// Une copie à proposer : où elle est, le projet qu'elle remplace, son âge.
#[derive(Debug, Clone, PartialEq)]
pub struct Recovery {
    pub copy: PathBuf,
    pub original: Option<PathBuf>,
    pub age: String,
}

impl Recovery {
    pub fn name(&self) -> String {
        self.original.as_ref().and_then(|p| p.file_name()).map_or_else(|| t!("Sans titre.mkc").to_owned(), |n| n.to_string_lossy().into_owned())
    }
}

/// Écrit les copies du projet (`bytes` : archive .mkc complète).
pub fn save(bytes: &[u8], original: Option<&Path>) -> Result<(), String> {
    let d = dir();
    std::fs::create_dir_all(&d).map_err(|e| format!("{} : {e}", d.display()))?;
    write_atomic(&d.join(COPY), bytes)?;
    let info = serde_json::to_vec_pretty(&Info { original: original.map(Path::to_path_buf) }).map_err(|e| e.to_string())?;
    write_atomic(&d.join(INFO), &info)?;
    if let Some(side) = original.and_then(side_copy) {
        write_atomic(&side, bytes)?;
    }
    Ok(())
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    std::fs::write(&tmp, bytes).map_err(|e| format!("{} : {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{} : {e}", path.display()))
}

/// Efface les copies (enregistrement, fermeture normale, copie reprise ou écartée).
pub fn clear(original: Option<&Path>) {
    let d = dir();
    let _ = std::fs::remove_file(d.join(COPY));
    let _ = std::fs::remove_file(d.join(INFO));
    if let Some(side) = original.and_then(side_copy) {
        let _ = std::fs::remove_file(side);
    }
}

fn age(path: &Path) -> String {
    let secs = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).map_or(0, |d| d.as_secs());
    match secs / 60 {
        0 => t!("il y a moins d'une minute").to_owned(),
        m if m < 60 => tf!("il y a {m} min"),
        m if m < 48 * 60 => tf!("il y a {} h", m / 60),
        m => tf!("il y a {} jours", m / 1440),
    }
}

/// Une copie locale attend-elle d'être reprise ?
pub fn existe() -> bool {
    dir().join(COPY).is_file()
}

/// Copie locale laissée par un plantage, à proposer au démarrage.
pub fn pending() -> Option<Recovery> {
    let d = dir();
    let copy = d.join(COPY);
    if !copy.is_file() {
        return None;
    }
    let info: Info = std::fs::read(d.join(INFO)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    Some(Recovery { age: age(&copy), copy, original: info.original })
}

/// Copie `~$nom.mkc` plus récente que le projet qu'on ouvre.
pub fn side_pending(project: &Path) -> Option<Recovery> {
    let side = side_copy(project)?;
    let modified = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let (s, p) = (modified(&side)?, modified(project)?);
    (s > p).then(|| Recovery { age: age(&side), copy: side, original: Some(project.to_path_buf()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn side_copy_name_starts_with_tilde_dollar() {
        assert_eq!(side_copy(Path::new("C:/projets/porte-cles.mkc")), Some(PathBuf::from("C:/projets/~$porte-cles.mkc")));
    }

    #[test]
    fn newer_side_copy_is_offered() {
        let d = std::env::temp_dir().join(format!("mc-reprise-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let p = d.join("a.mkc");
        assert!(std::fs::write(&p, b"v1").is_ok());
        assert!(side_pending(&p).is_none());
        std::thread::sleep(Duration::from_millis(1100));
        let Some(side) = side_copy(&p) else { panic!("nom") };
        assert!(std::fs::write(&side, b"v2").is_ok());
        assert!(side_pending(&p).is_some_and(|r| r.copy == side));
        let _ = std::fs::remove_dir_all(&d);
    }
}
