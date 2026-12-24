//! Où vivent les fichiers de la classe : un dossier (local, réseau ou synchronisé) ou un espace
//! WebDAV (Nuage apps.education, Nextcloud, kDrive, NAS...). Le dépôt d'un élève passe par un lien
//! de partage Nextcloud en « dépôt seul », sans compte.

use std::path::{Path, PathBuf};
use std::time::Duration;

use makercraft_langue::{t, tf};
use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use ureq::http::{Request, StatusCode};

/// Dossiers créés sous `MakerCraft`.
pub const ARBORESCENCE: [&str; 13] = [
    "Projets",
    "Classe",
    "Classe/Depots",
    "Classe/Valides",
    "Classe/A_reprendre",
    "Classe/Modeles",
    "Bibliotheque",
    "Bibliotheque/Machines",
    "Bibliotheque/Brides",
    "Bibliotheque/Outils",
    "Sauvegardes",
    "Journal",
    "Partage",
];
pub const DEPOTS: &str = "Classe/Depots";
pub const VALIDES: &str = "Classe/Valides";
pub const A_REPRENDRE: &str = "Classe/A_reprendre";

/// Un projet de classe pèse quelques Mo : au-delà, on refuse de le charger.
const TAILLE_MAX: u64 = 64 << 20;

/// Une adresse en clair laisserait passer le mot de passe : seul le poste lui-même est toléré.
fn adresse(u: &str) -> Result<String, String> {
    let u = u.trim().trim_end_matches('/');
    let local = ["http://localhost", "http://127.0.0.1"].iter().any(|p| u.strip_prefix(p).is_some_and(|r| r.is_empty() || r.starts_with([':', '/'])));
    if (u.starts_with("https://") && u.len() > 10) || local { Ok(u.to_owned()) } else { Err(t!("l'adresse doit commencer par https://").into()) }
}

/// Un nom ou un chemin dans une adresse : chaque partie est encodée, les `/` restent.
fn encoder(chemin: &str) -> String {
    let mut r = String::new();
    for b in chemin.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            r.push(char::from(b));
        } else {
            r.push_str(&format!("%{b:02X}"));
        }
    }
    r
}

fn decoder(s: &str) -> String {
    let b = s.as_bytes();
    let mut r = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| s.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        r.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&r).into_owned()
}

fn agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .http_status_as_error(false)
        .allow_non_standard_methods(true)
        // une redirection vers un autre site ne doit pas emporter le mot de passe
        .max_redirects(0)
        .build()
        .into()
}

fn dire(s: StatusCode) -> String {
    match s.as_u16() {
        301..=308 => t!("l'adresse a changé (redirection) : relevez-la dans les paramètres du site").into(),
        401 => t!("identifiant ou mot de passe refusé").into(),
        403 => t!("accès refusé").into(),
        404 | 409 => t!("dossier introuvable").into(),
        405 => t!("ce lien n'accepte pas de dépôt").into(),
        413 | 507 => t!("plus de place dans l'espace en ligne").into(),
        429 => t!("trop de demandes, réessayez dans quelques minutes").into(),
        n => tf!("réponse {n} du serveur"),
    }
}

fn demander(methode: &str, url: &str, entetes: &[(&str, &str)], corps: &[u8]) -> Result<(StatusCode, Vec<u8>), String> {
    let mut q = Request::builder().method(methode).uri(url).header("User-Agent", "MakerCraft");
    for (k, v) in entetes {
        q = q.header(*k, *v);
    }
    let q = q.body(corps).map_err(|e| e.to_string())?;
    let mut r = agent().run(q).map_err(|e| tf!("pas de réponse du site ({e})"))?;
    let s = r.status();
    let b = r.body_mut().with_config().limit(TAILLE_MAX).read_to_vec().map_err(|e| e.to_string())?;
    Ok((s, b))
}

/// Espace WebDAV du prof.
#[derive(Clone)]
pub struct WebDav {
    base: String,
    autorisation: String,
}

impl std::fmt::Debug for WebDav {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "WebDav({})", self.base)
    }
}

impl WebDav {
    /// `adresse` : dossier racine de l'utilisateur ; MakerCraft travaille dans son sous-dossier.
    pub fn new(adresse_racine: &str, identifiant: &str, mot: &str) -> Result<Self, String> {
        if identifiant.trim().is_empty() || mot.is_empty() {
            return Err(t!("il manque l'identifiant ou le mot de passe d'application").into());
        }
        let a = adresse(adresse_racine)?;
        let base = if a.ends_with("/MakerCraft") { a } else { format!("{a}/MakerCraft") };
        Ok(Self { base, autorisation: format!("Basic {}", STANDARD.encode(format!("{}:{mot}", identifiant.trim()))) })
    }

    fn url(&self, chemin: &str) -> String {
        if chemin.is_empty() { self.base.clone() } else { format!("{}/{}", self.base, encoder(chemin)) }
    }

    fn faire(&self, m: &str, chemin: &str, plus: &[(&str, &str)], corps: &[u8]) -> Result<(StatusCode, Vec<u8>), String> {
        let mut e = vec![("Authorization", self.autorisation.as_str())];
        e.extend_from_slice(plus);
        demander(m, &self.url(chemin), &e, corps)
    }

    fn creer_dossier(&self, chemin: &str) -> Result<bool, String> {
        match self.faire("MKCOL", chemin, &[], &[])?.0 {
            s if s.is_success() => Ok(true),
            // le dossier existe déjà
            StatusCode::METHOD_NOT_ALLOWED => Ok(false),
            s => Err(dire(s)),
        }
    }

    /// Vérifie l'accès et crée les dossiers qui manquent. Renvoie leur nombre.
    pub fn preparer(&self) -> Result<usize, String> {
        let mut n = usize::from(self.creer_dossier("")?);
        for d in ARBORESCENCE {
            n += usize::from(self.creer_dossier(d)?);
        }
        Ok(n)
    }

    fn liste(&self, dossier: &str) -> Result<Vec<String>, String> {
        let (s, b) = self.faire("PROPFIND", dossier, &[("Depth", "1")], &[])?;
        if !s.is_success() {
            return Err(dire(s));
        }
        noms(&String::from_utf8_lossy(&b))
    }
}

/// Noms des fichiers d'une réponse `PROPFIND` (les dossiers finissent par `/`, ils sont écartés).
fn noms(xml: &str) -> Result<Vec<String>, String> {
    let d = roxmltree::Document::parse(xml).map_err(|_| t!("réponse inattendue : ce n'est pas une adresse WebDAV").to_owned())?;
    Ok(d.descendants()
        .filter(|n| n.has_tag_name(("DAV:", "href")))
        .filter_map(|n| n.text())
        .filter(|h| !h.trim().ends_with('/'))
        .filter_map(|h| h.trim().rsplit('/').next().map(decoder))
        .filter(|n| !n.is_empty() && !n.contains(['/', '\\']))
        .collect())
}

/// Espace de rangement de la classe.
#[derive(Debug, Clone)]
pub enum Espace {
    Dossier(PathBuf),
    WebDav(WebDav),
}

impl Espace {
    pub fn preparer(&self) -> Result<usize, String> {
        match self {
            Self::Dossier(d) => {
                let mut n = 0;
                for s in ARBORESCENCE {
                    let p = d.join(s);
                    if !p.is_dir() {
                        std::fs::create_dir_all(&p).map_err(|e| format!("{} : {e}", p.display()))?;
                        n += 1;
                    }
                }
                Ok(n)
            }
            Self::WebDav(w) => w.preparer(),
        }
    }

    pub fn liste(&self, dossier: &str) -> Result<Vec<String>, String> {
        let mut v = match self {
            Self::Dossier(d) => {
                let d = d.join(dossier);
                let r = std::fs::read_dir(&d).map_err(|e| format!("{} : {e}", d.display()))?;
                r.flatten().filter(|e| e.path().is_file()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
            }
            Self::WebDav(w) => w.liste(dossier)?,
        };
        v.sort();
        Ok(v)
    }

    pub fn lire(&self, chemin: &str) -> Result<Vec<u8>, String> {
        match self {
            Self::Dossier(d) => {
                let p = d.join(chemin);
                let e = |e: std::io::Error| format!("{} : {e}", p.display());
                if std::fs::metadata(&p).map_err(e)?.len() > TAILLE_MAX {
                    return Err(tf!("{} est trop gros", p.display()));
                }
                std::fs::read(&p).map_err(e)
            }
            Self::WebDav(w) => match w.faire("GET", chemin, &[], &[])? {
                (s, b) if s.is_success() => Ok(b),
                (s, _) => Err(dire(s)),
            },
        }
    }

    pub fn ecrire(&self, chemin: &str, b: &[u8]) -> Result<(), String> {
        match self {
            Self::Dossier(d) => crate::acces::remplacer(&d.join(chemin), b),
            Self::WebDav(w) => match w.faire("PUT", chemin, &[], b)?.0 {
                s if s.is_success() => Ok(()),
                s => Err(dire(s)),
            },
        }
    }

    /// Range un fichier dans un autre dossier : copié d'abord, effacé ensuite.
    pub fn ranger(&self, nom: &str, de: &str, vers: &str) -> Result<(), String> {
        let b = self.lire(&format!("{de}/{nom}"))?;
        self.ecrire(&format!("{vers}/{nom}"), &b)?;
        self.effacer(&format!("{de}/{nom}"))
    }

    pub fn effacer(&self, chemin: &str) -> Result<(), String> {
        match self {
            Self::Dossier(d) => match std::fs::remove_file(d.join(chemin)) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.to_string()),
                _ => Ok(()),
            },
            Self::WebDav(w) => match w.faire("DELETE", chemin, &[], &[])?.0 {
                s if s.is_success() || s == StatusCode::NOT_FOUND => Ok(()),
                s => Err(dire(s)),
            },
        }
    }
}

/// Où l'élève remet son travail.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remise {
    Dossier(PathBuf),
    /// Lien de partage Nextcloud : `https://nuage.../s/JETON`.
    Lien(String),
}

/// Site et jeton d'un lien de partage.
fn lien(l: &str) -> Result<(String, String), String> {
    let l = adresse(l.split(['?', '#']).next().unwrap_or_default())?;
    let (site, jeton) = l.rsplit_once("/s/").ok_or(t!("ce n'est pas un lien de partage (il contient /s/ suivi d'un code)"))?;
    if jeton.is_empty() || !jeton.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
        return Err(t!("le code du lien de partage est illisible").into());
    }
    Ok((site.trim_end_matches("/index.php").to_owned(), jeton.to_owned()))
}

impl Remise {
    pub fn verifier(&self) -> Result<(), String> {
        match self {
            Self::Dossier(d) => {
                if d.is_dir() {
                    Ok(())
                } else {
                    Err(tf!("{} est introuvable", d.display()))
                }
            }
            Self::Lien(l) => lien(l).map(|_| ()),
        }
    }

    /// Remet un fichier. Un dépôt seul ne permet ni de lire ni de remplacer ceux des autres.
    pub fn envoyer(&self, nom: &str, b: &[u8]) -> Result<(), String> {
        match self {
            Self::Dossier(d) => {
                self.verifier()?;
                let p: &Path = &d.join(nom);
                std::fs::write(p, b).map_err(|e| format!("{} : {e}", p.display()))
            }
            Self::Lien(l) => {
                let (site, jeton) = lien(l)?;
                let aut = format!("Basic {}", STANDARD.encode(format!("{jeton}:")));
                let url = format!("{site}/public.php/webdav/{}", encoder(nom));
                match demander("PUT", &url, &[("Authorization", &aut), ("X-Requested-With", "XMLHttpRequest")], b)?.0 {
                    s if s.is_success() => Ok(()),
                    StatusCode::UNAUTHORIZED | StatusCode::NOT_FOUND => {
                        Err(t!("ce lien de dépôt n'est plus valable : demandez-en un au professeur").into())
                    }
                    s => Err(dire(s)),
                }
            }
        }
    }
}

/// Site d'une adresse, pour ranger son mot de passe : `nuage04` pour `https://nuage04.apps.education.fr/...`.
pub fn coffre(adresse: &str) -> String {
    let hote = adresse.split("//").nth(1).unwrap_or(adresse).split(['/', ':']).next().unwrap_or_default();
    format!("MakerCraft/{}", hote.split('.').next().unwrap_or_default())
}

/// Mot de passe d'application rangé dans le Gestionnaire d'identification de Windows.
pub fn mot_range(adresse: &str, identifiant: &str) -> Option<String> {
    keyring::Entry::new_with_target(&coffre(adresse), "MakerCraft", identifiant).ok()?.get_password().ok().filter(|m| !m.is_empty())
}

/// Range le mot de passe, ou l'oublie s'il est vide.
pub fn ranger_mot(adresse: &str, identifiant: &str, mot: &str) -> Result<(), String> {
    let e = keyring::Entry::new_with_target(&coffre(adresse), "MakerCraft", identifiant).map_err(|e| e.to_string())?;
    if mot.is_empty() {
        return match e.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.to_string()),
        };
    }
    e.set_password(mot).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};

    type Fichiers = Arc<Mutex<BTreeMap<String, Option<Vec<u8>>>>>;

    /// Petit serveur WebDAV d'essai, sur le poste : dossiers (`None`) et fichiers en mémoire.
    fn serveur() -> (String, Fichiers) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap_or_else(|e| panic!("{e}"));
        let url = format!("http://127.0.0.1:{}", l.local_addr().map(|a| a.port()).unwrap_or(0));
        let f: Fichiers = Arc::default();
        let g = f.clone();
        std::thread::spawn(move || {
            for mut c in l.incoming().flatten() {
                let mut r = BufReader::new(c.try_clone().unwrap_or_else(|e| panic!("{e}")));
                let mut l = String::new();
                let _ = r.read_line(&mut l);
                let mut t = l.split_whitespace();
                let (m, u) = (t.next().unwrap_or("").to_owned(), decoder(t.next().unwrap_or("")));
                let (mut n, mut aut) = (0usize, String::new());
                loop {
                    let mut h = String::new();
                    if r.read_line(&mut h).unwrap_or(0) < 3 {
                        break;
                    }
                    if let Some((k, v)) = h.split_once(':') {
                        match k.to_lowercase().as_str() {
                            "content-length" => n = v.trim().parse().unwrap_or(0),
                            "authorization" => aut = v.trim().to_owned(),
                            _ => {}
                        }
                    }
                }
                let mut b = vec![0; n];
                let _ = r.read_exact(&mut b);
                let mut f = g.lock().unwrap_or_else(|e| panic!("{e}"));
                let depot = u.strip_prefix("/public.php/webdav/").map(|n| format!("/dav/MakerCraft/Classe/Depots/{n}"));
                let attendu = if depot.is_some() { "JETON:" } else { "prof:mot" };
                let (code, corps) = if aut != format!("Basic {}", STANDARD.encode(attendu)) {
                    (401, String::new())
                } else {
                    match m.as_str() {
                        "MKCOL" if f.contains_key(&u) => (405, String::new()),
                        "MKCOL" => {
                            f.insert(u, None);
                            (201, String::new())
                        }
                        "PUT" => {
                            f.insert(depot.unwrap_or(u), Some(b));
                            (201, String::new())
                        }
                        "GET" => match f.get(&u) {
                            Some(Some(b)) => (200, String::from_utf8_lossy(b).into_owned()),
                            _ => (404, String::new()),
                        },
                        "DELETE" => (if f.remove(&u).is_some() { 204 } else { 404 }, String::new()),
                        "PROPFIND" => {
                            let h: String = f
                                .iter()
                                .filter(|(k, _)| k.starts_with(&u))
                                .map(|(k, v)| {
                                    format!("<d:response><d:href>{}{}</d:href></d:response>", encoder(k), if v.is_none() { "/" } else { "" })
                                })
                                .collect();
                            (207, format!("<?xml version=\"1.0\"?><d:multistatus xmlns:d=\"DAV:\">{h}</d:multistatus>"))
                        }
                        _ => (400, String::new()),
                    }
                };
                let _ = write!(c, "HTTP/1.1 {code} X\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{corps}", corps.len());
            }
        });
        (url, f)
    }

    #[test]
    fn a_deposit_goes_through_the_link_and_is_read_by_the_teacher() {
        let (url, _f) = serveur();
        let e = Espace::WebDav(WebDav::new(&format!("{url}/dav/"), "prof", "mot").unwrap_or_else(|e| panic!("{e}")));
        assert_eq!(e.preparer(), Ok(ARBORESCENCE.len() + 1));
        assert_eq!(e.preparer(), Ok(0));
        let r = Remise::Lien(format!("{url}/index.php/s/JETON?x=1"));
        r.envoyer("5A Zoé.mkc", b"projet").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(e.liste(DEPOTS), Ok(vec!["5A Zoé.mkc".to_owned()]));
        assert_eq!(e.lire("Classe/Depots/5A Zoé.mkc"), Ok(b"projet".to_vec()));
        assert_eq!(e.effacer("Classe/Depots/5A Zoé.mkc"), Ok(()));
        assert_eq!(e.liste(DEPOTS), Ok(vec![]));
        assert!(Remise::Lien(format!("{url}/s/AUTRE")).envoyer("a", b"").is_err_and(|e| e.contains("plus valable")));
        let faux = WebDav::new(&format!("{url}/dav"), "prof", "x").unwrap_or_else(|e| panic!("{e}"));
        assert!(faux.preparer().is_err_and(|e| e.contains("refusé")));
        assert!(!format!("{faux:?}").contains("Basic"));
    }

    #[test]
    fn a_folder_does_the_same_job() {
        let d = std::env::temp_dir().join(format!("mc-classe-espace-{}", std::process::id()));
        let e = Espace::Dossier(d.clone());
        assert_eq!(e.preparer().map(|n| n > 5), Ok(true));
        Remise::Dossier(d.join(DEPOTS)).envoyer("a.mkc", b"x").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(e.liste(DEPOTS), Ok(vec!["a.mkc".to_owned()]));
        assert!(Remise::Dossier(d.join("absent")).envoyer("a", b"").is_err());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn addresses_are_checked() {
        assert!(WebDav::new("http://nuage.fr/dav", "a", "b").is_err());
        assert!(WebDav::new("http://localhost.pirate.fr/dav", "a", "b").is_err());
        assert_eq!(lien("https://n.fr/index.php/s/Ab3#x"), Ok(("https://n.fr".into(), "Ab3".into())));
        assert!(lien("https://n.fr/s/../x").is_err() && lien("https://n.fr/x").is_err());
        assert_eq!(coffre("https://nuage04.apps.education.fr/remote.php/dav"), "MakerCraft/nuage04");
        assert!(noms("<html>").is_err());
    }
}
