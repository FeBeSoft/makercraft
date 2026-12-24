//! Archive `.mkc` au format 2 : `mimetype` en tête, manifeste, parties versionnées.
//!
//! Spécification : `docs/reference/format-mkc.md`.

use std::collections::BTreeSet;
use std::io::{Cursor, Read, Write};

use makercraft_langue::{t, tf};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

/// Contenu exact de l'entrée `mimetype`, première entrée de l'archive, non compressée.
pub const MIMETYPE: &str = "application/vnd.febe.makercraft";
pub const MIMETYPE_ENTRY: &str = "mimetype";
pub const MANIFEST_ENTRY: &str = "manifest.json";
/// Version du format de l'archive.
pub const FORMAT_VERSION: u32 = 2;
/// Plafond par partie et au total, vérifiés pendant la décompression (archives piégées).
pub const MAX_PART: u64 = 64 << 20;
pub const MAX_TOTAL: u64 = 256 << 20;

/// Ligne du manifeste.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ManifestPart {
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    /// Entier pour nos parties, version de CadCraft ou SolidCraft pour les natifs, absent pour un média.
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub version: Value,
    pub sha256: String,
    pub size: u64,
}

/// Sommaire de l'archive (`manifest.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    pub format: String,
    pub format_version: u32,
    pub generator: String,
    pub saved: String,
    pub parts: Vec<ManifestPart>,
}

/// Partie de l'archive : sa ligne du manifeste et son contenu décompressé.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub entry: ManifestPart,
    pub bytes: Vec<u8>,
}

impl Part {
    pub fn new(path: &str, kind: &str, version: Value, bytes: Vec<u8>) -> Self {
        let entry = ManifestPart { path: path.to_owned(), kind: kind.to_owned(), version, sha256: sha256_hex(&bytes), size: bytes.len() as u64 };
        Self { entry, bytes }
    }

    /// Version entière de la partie (0 si absente ou non entière).
    pub fn int_version(&self) -> u64 {
        self.entry.version.as_u64().unwrap_or(0)
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn zerr(e: impl std::fmt::Display) -> String {
    tf!("archive .mkc : {e}")
}

/// Refuse les chemins dangereux : absolus, `..`, antislash, lecteur Windows, caractères de contrôle.
pub fn check_name(name: &str) -> Result<(), String> {
    let bad = name.is_empty()
        || name.starts_with('/')
        || name.contains('\\')
        || name.contains(':')
        || name.chars().any(char::is_control)
        || name.split('/').any(|s| s.is_empty() || s == "." || s == "..");
    if bad { Err(tf!("archive .mkc : chemin refusé « {name} »")) } else { Ok(()) }
}

/// Vrai si l'archive commence par l'entrée `mimetype` de MakerCraft (format 2), même renommée.
pub fn is_v2(bytes: &[u8]) -> bool {
    let name = MIMETYPE_ENTRY.as_bytes();
    if bytes.len() < 30 || &bytes[..4] != b"PK\x03\x04" {
        return false;
    }
    let n = usize::from(u16::from_le_bytes([bytes[26], bytes[27]]));
    let extra = usize::from(u16::from_le_bytes([bytes[28], bytes[29]]));
    let data = 30 + n + extra;
    n == name.len() && bytes.get(30..30 + n) == Some(name) && bytes.get(data..data + MIMETYPE.len()) == Some(MIMETYPE.as_bytes())
}

/// Lit toutes les entrées du zip avec les contrôles de sécurité (chemins, doublons, liens, tailles).
pub fn read_entries(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, String> {
    let mut a = zip::ZipArchive::new(Cursor::new(bytes)).map_err(zerr)?;
    let mut seen = BTreeSet::new();
    let mut total = 0u64;
    let mut out = Vec::new();
    for i in 0..a.len() {
        let f = a.by_index(i).map_err(zerr)?;
        let name = f.name().map_err(zerr)?.into_owned();
        if f.is_dir() {
            continue;
        }
        if f.is_symlink() {
            return Err(tf!("archive .mkc : lien symbolique refusé « {name} »"));
        }
        check_name(&name)?;
        if !seen.insert(name.clone()) {
            return Err(tf!("archive .mkc : entrée en double « {name} »"));
        }
        let mut v = Vec::new();
        let n = f.take(MAX_PART + 1).read_to_end(&mut v).map_err(zerr)? as u64;
        if n > MAX_PART {
            return Err(tf!("archive .mkc : partie trop grosse « {name} »"));
        }
        total += n;
        if total > MAX_TOTAL {
            return Err(t!("archive .mkc : contenu décompressé trop gros").into());
        }
        out.push((name, v));
    }
    Ok(out)
}

/// Date et heure UTC au format ISO 8601 (`2026-12-05T20:40:00Z`), et la même date pour le zip.
pub fn now_utc() -> (String, zip::DateTime) {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let days = i64::try_from(secs / 86_400).unwrap_or(0);
    let rem = secs % 86_400;
    let (y, m, d) = civil_from_days(days);
    let (hh, mm, ss) = (rem / 3600, rem % 3600 / 60, rem % 60);
    let iso = format!("{y:04}-{m:02}-{d:02}T{hh:02}:{mm:02}:{ss:02}Z");
    let zd = zip::DateTime::from_date_and_time(
        u16::try_from(y).unwrap_or(1980),
        u8::try_from(m).unwrap_or(1),
        u8::try_from(d).unwrap_or(1),
        u8::try_from(hh).unwrap_or(0),
        u8::try_from(mm).unwrap_or(0),
        u8::try_from(ss).unwrap_or(0),
    )
    .unwrap_or_default();
    (iso, zd)
}

/// Jours depuis le 1er janvier 1970 vers (année, mois, jour), algorithme de H. Hinnant.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

/// Écrit l'archive : `mimetype` (non compressé), `manifest.json`, `projet/projet.json`, puis les
/// autres parties par chemin.
pub fn write_archive(parts: &[Part], generator: &str) -> Result<Vec<u8>, String> {
    let mut sorted: Vec<&Part> = parts.iter().collect();
    sorted.sort_by(|a, b| (a.entry.path != crate::PROJET_PART, &a.entry.path).cmp(&(b.entry.path != crate::PROJET_PART, &b.entry.path)));
    let (saved, date) = now_utc();
    let manifest = Manifest {
        format: "makercraft".into(),
        format_version: FORMAT_VERSION,
        generator: generator.to_owned(),
        saved,
        parts: sorted.iter().map(|p| p.entry.clone()).collect(),
    };
    let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
    let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored).last_modified_time(date);
    let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated).last_modified_time(date);
    z.start_file(MIMETYPE_ENTRY, stored).map_err(zerr)?;
    z.write_all(MIMETYPE.as_bytes()).map_err(zerr)?;
    z.start_file(MANIFEST_ENTRY, deflated).map_err(zerr)?;
    z.write_all(&serde_json::to_vec_pretty(&manifest).map_err(zerr)?).map_err(zerr)?;
    for p in sorted {
        check_name(&p.entry.path)?;
        z.start_file(p.entry.path.as_str(), deflated).map_err(zerr)?;
        z.write_all(&p.bytes).map_err(zerr)?;
    }
    Ok(z.finish().map_err(zerr)?.into_inner())
}
