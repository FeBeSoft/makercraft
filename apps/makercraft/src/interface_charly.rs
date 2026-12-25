//! « Interface Charly » : programme séparé et facultatif, que MakerCraft installe à la demande
//! (Options > Machines), lance et avec lequel il échange des messages JSON, une ligne par
//! message. Contrat : `docs/reference/modules-machines.md`. MakerCraft est complet sans lui et ne
//! contient rien de la liaison des Charly Robot.
//!
//! Installation : la dernière version publiée sur GitHub (ou une archive déjà téléchargée), son
//! empreinte SHA-256 vérifiée, la licence affichée et acceptée, puis un premier échange avec le
//! programme avant de remplacer l'ancienne version. Tout passe par `curl`, fourni par Windows,
//! et seulement après un clic.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::time::{Duration, Instant};

use eframe::egui::{self, ComboBox, RichText, ScrollArea};
use makercraft_langue::{t, tf};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::fichiers_charly::{self, Lecteur};
use crate::prefs::Prefs;
use crate::theme::{self, Palette};
use crate::widgets::{self, Kind};

/// Version du contrat JSON que MakerCraft sait parler.
const CONTRAT: u64 = 1;
const NOM: &str = "charly-interface";
const DEPOT: &str = "FeBeSoft/charly-interface";
pub const PAGE: &str = "https://github.com/FeBeSoft/charly-interface";
/// Seule adresse acceptée pour une archive.
const PREFIXE: &str = "https://github.com/FeBeSoft/charly-interface/releases/download/";
/// Fichiers gardés de l'archive ; tout autre nom est ignoré.
const FICHIERS: [&str; 6] = ["charly-interface.exe", "LICENCE.md", "LICENSE-en.md", "POURQUOI-PAS-GPL.md", "LISEZMOI.txt", "TIERS.txt"];
const TAILLE_MAX: u64 = 40 * 1024 * 1024;

fn nom_exe() -> &'static str {
    if cfg!(windows) { "charly-interface.exe" } else { "charly-interface" }
}

/// Dossier d'installation de ce poste, sans droits d'administrateur.
fn dossier_local() -> PathBuf {
    let base = if cfg!(test) { None } else { std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("FeBe").join("MakerCraft")) };
    base.unwrap_or_else(Prefs::dir).join("modules").join(NOM)
}

/// Fiche écrite à côté du programme installé, et fiche publiée avec chaque version.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Fiche {
    pub interface: u64,
    pub version: String,
    pub archive: String,
    pub sha256: String,
}

impl Fiche {
    fn lire(texte: &str) -> Result<Self, String> {
        let f: Self = serde_json::from_str(texte.trim_start_matches('\u{feff}')).map_err(|e| tf!("fiche de version illisible : {e}"))?;
        if f.sha256.len() != 64 || !f.sha256.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(t!("fiche de version sans empreinte SHA-256").to_owned());
        }
        Ok(f)
    }
}

/// Programme installé : dossier du poste d'abord, puis dossier commun de l'établissement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Installee {
    pub dossier: PathBuf,
    pub version: String,
    pub commun: bool,
}

fn chercher(commun: &str) -> Option<Installee> {
    let mut l = vec![(dossier_local(), false)];
    if !commun.trim().is_empty() {
        l.push((Path::new(commun.trim()).join(NOM), true));
    }
    l.into_iter().find(|(d, _)| d.join(nom_exe()).is_file()).map(|(dossier, commun)| {
        let version = std::fs::read_to_string(dossier.join("version.json"))
            .ok()
            .and_then(|t| serde_json::from_str::<Fiche>(&t).ok())
            .map(|f| f.version)
            .unwrap_or_default();
        Installee { dossier, version, commun }
    })
}

fn empreinte(b: &[u8]) -> String {
    Sha256::digest(b).iter().map(|x| format!("{x:02x}")).collect()
}

/// Archive prête à installer, licence sous les yeux.
struct Prete {
    fiche: Fiche,
    fichiers: BTreeMap<String, Vec<u8>>,
    /// L'empreinte a été comparée à celle de la fiche publiée.
    verifiee: bool,
    accepte: bool,
}

/// Contenu utile de l'archive : noms attendus seulement, à la racine ou dans un dossier.
fn ouvrir_archive(zip: &[u8]) -> Result<BTreeMap<String, Vec<u8>>, String> {
    let mut a = zip::ZipArchive::new(Cursor::new(zip)).map_err(|e| tf!("archive illisible : {e}"))?;
    let mut out = BTreeMap::new();
    for i in 0..a.len() {
        let f = a.by_index(i).map_err(|e| tf!("archive illisible : {e}"))?;
        // seul le nom compte, jamais le chemin écrit dans l'archive
        let nom = f.name().map_err(|e| e.to_string())?.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        if !FICHIERS.contains(&nom.as_str()) {
            continue;
        }
        let mut b = Vec::new();
        f.take(TAILLE_MAX + 1).read_to_end(&mut b).map_err(|e| format!("{nom} : {e}"))?;
        if b.len() as u64 > TAILLE_MAX {
            return Err(tf!("{nom} : fichier trop gros"));
        }
        out.insert(nom, b);
    }
    for n in ["charly-interface.exe", "LICENCE.md"] {
        if !out.contains_key(n) {
            return Err(tf!("cette archive n'est pas celle de l'Interface Charly ({n} absent)"));
        }
    }
    Ok(out)
}

/// Contrôle l'empreinte (si la fiche est connue) puis ouvre l'archive.
fn preparer(zip: &[u8], fiche: Option<Fiche>) -> Result<Prete, String> {
    let sha = empreinte(zip);
    let verifiee = fiche.is_some();
    let fiche = match fiche {
        Some(f) if !f.sha256.eq_ignore_ascii_case(&sha) => {
            return Err(tf!(
                "L'archive ne correspond pas à son empreinte SHA-256 : elle n'est pas installée.\nAttendue : {}\nCalculée : {sha}",
                f.sha256
            ));
        }
        Some(f) if f.interface != CONTRAT => return Err(tf!("Cette version (contrat {}) demande une autre version de MakerCraft.", f.interface)),
        Some(f) => f,
        None => Fiche { interface: CONTRAT, sha256: sha, ..Fiche::default() },
    };
    Ok(Prete { fiche, fichiers: ouvrir_archive(zip)?, verifiee, accepte: false })
}

fn sans_console(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

fn telecharger(url: &str) -> Result<Vec<u8>, String> {
    let mut cmd = Command::new("curl");
    cmd.args(["-s", "-f", "-L", "--proto", "=https", "--proto-redir", "=https", "--max-time", "120", "--max-filesize"]);
    cmd.args([TAILLE_MAX.to_string().as_str(), "-H", "User-Agent: MakerCraft", url]);
    sans_console(&mut cmd);
    let out = cmd.output().map_err(|e| tf!("curl introuvable ({e})"))?;
    if out.status.success() {
        Ok(out.stdout)
    } else {
        Err(t!("pas de réponse de GitHub (connexion internet ou filtrage de l'établissement ?)").to_owned())
    }
}

/// Adresse de `version.json` dans la version publiée la plus récente (préversions comprises).
fn adresse_fiche(releases: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(releases).map_err(|e| tf!("réponse de GitHub illisible : {e}"))?;
    let publiees = v.as_array().into_iter().flatten().filter(|r| r["draft"] != true);
    publiees
        .flat_map(|r| r["assets"].as_array().into_iter().flatten())
        .filter(|a| a["name"] == "version.json")
        .find_map(|a| a["browser_download_url"].as_str())
        .filter(|u| u.starts_with(PREFIXE))
        .map(str::to_owned)
        .ok_or_else(|| t!("Aucune version n'est encore publiée. Une archive reçue autrement s'installe avec « Installer depuis un fichier ».").to_owned())
}

/// Fiche de la version publiée la plus récente, sans télécharger le programme.
fn fiche_publiee() -> Result<Fiche, String> {
    let l = telecharger(&format!("https://api.github.com/repos/{DEPOT}/releases?per_page=10"))?;
    Fiche::lire(&String::from_utf8_lossy(&telecharger(&adresse_fiche(&String::from_utf8_lossy(&l))?)?))
}

/// Numéro de la dernière version publiée (recherche des mises à jour).
pub fn derniere_version() -> Result<String, String> {
    fiche_publiee().map(|f| f.version)
}

/// Résultat d'une recherche : rien de plus récent, ou une archive prête à installer.
enum Trouvee {
    AJour(String),
    Nouvelle(Box<Prete>),
}

/// La version publiée remplace-t-elle celle du poste ? Une version inconnue est remplacée.
fn a_installer(publiee: &str, installee: Option<&str>) -> bool {
    installee.is_none_or(|i| i.is_empty() || crate::update::is_newer(publiee, i))
}

fn derniere(installee: Option<&str>) -> Result<Trouvee, String> {
    let fiche = fiche_publiee()?;
    if !a_installer(&fiche.version, installee) {
        return Ok(Trouvee::AJour(fiche.version));
    }
    if !fiche.archive.starts_with(PREFIXE) {
        return Err(t!("La fiche de version renvoie vers une adresse inattendue : rien n'est téléchargé.").to_owned());
    }
    preparer(&telecharger(&fiche.archive)?, Some(fiche)).map(|p| Trouvee::Nouvelle(Box::new(p)))
}

/// Archive choisie sur le disque ; `version.json` posé à côté sert à vérifier l'empreinte.
fn depuis_fichier(f: &Path) -> Result<Prete, String> {
    let taille = std::fs::metadata(f).map_err(|e| format!("{} : {e}", f.display()))?.len();
    if taille > TAILLE_MAX {
        return Err(t!("archive trop grosse").to_owned());
    }
    let zip = std::fs::read(f).map_err(|e| format!("{} : {e}", f.display()))?;
    let fiche = std::fs::read_to_string(f.with_file_name("version.json")).ok().map(|t| Fiche::lire(&t)).transpose()?;
    preparer(&zip, fiche)
}

/// Écrit la nouvelle version à côté, vérifie qu'elle répond, puis remplace l'ancienne.
fn installer(p: &Prete) -> Result<String, String> {
    let but = dossier_local();
    let (neuf, vieux) = (but.with_file_name(format!("{NOM}.nouveau")), but.with_file_name(format!("{NOM}.ancien")));
    let err = |d: &Path, e: std::io::Error| format!("{} : {e}", d.display());
    for d in [&neuf, &vieux] {
        if d.exists() {
            std::fs::remove_dir_all(d).map_err(|e| err(d, e))?;
        }
    }
    std::fs::create_dir_all(&neuf).map_err(|e| err(&neuf, e))?;
    for (n, b) in &p.fichiers {
        std::fs::write(neuf.join(n), b).map_err(|e| err(&neuf.join(n), e))?;
    }
    let mut c = Client::lancer(&neuf.join(nom_exe()))?;
    let r = c.bonjour()?;
    drop(c);
    let version = r["version"].as_str().unwrap_or_default().to_owned();
    let fiche = Fiche { version: version.clone(), ..p.fiche.clone() };
    let t = serde_json::to_string_pretty(&fiche).map_err(|e| e.to_string())?;
    std::fs::write(neuf.join("version.json"), t).map_err(|e| err(&neuf, e))?;
    if but.exists() {
        std::fs::rename(&but, &vieux).map_err(|e| err(&but, e))?;
    }
    if let Err(e) = std::fs::rename(&neuf, &but) {
        // l'ancienne version reste utilisable
        let _ = std::fs::rename(&vieux, &but);
        return Err(err(&but, e));
    }
    let _ = std::fs::remove_dir_all(&vieux);
    Ok(version)
}

/// Programme lancé : une requête par ligne, les réponses arrivent par un canal.
pub struct Client {
    enfant: Child,
    entree: Option<ChildStdin>,
    lignes: Receiver<String>,
    suivant: u64,
    /// Requêtes sans réponse : numéro, commande.
    attente: BTreeMap<u64, &'static str>,
}

impl Client {
    pub fn lancer(exe: &Path) -> Result<Self, String> {
        let mut cmd = Command::new(exe);
        cmd.arg("service").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null());
        sans_console(&mut cmd);
        let mut enfant = cmd.spawn().map_err(|e| format!("{} : {e}", exe.display()))?;
        let entree = enfant.stdin.take();
        let sortie = enfant.stdout.take().ok_or(t!("sortie du programme indisponible"))?;
        let (tx, lignes) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(sortie).lines() {
                let Ok(l) = l else { break };
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        Ok(Self { enfant, entree, lignes, suivant: 1, attente: BTreeMap::new() })
    }

    fn demander(&mut self, cmd: &'static str, mut q: Value) -> Result<(), String> {
        let id = self.suivant;
        self.suivant += 1;
        q["id"] = json!(id);
        q["cmd"] = json!(cmd);
        let e = self.entree.as_mut().ok_or(t!("programme fermé"))?;
        writeln!(e, "{q}").and_then(|()| e.flush()).map_err(|_| t!("L'Interface Charly s'est arrêtée.").to_owned())?;
        self.attente.insert(id, cmd);
        Ok(())
    }

    /// Réponse d'une ligne reçue, avec la commande à laquelle elle répond.
    fn lire(&mut self, l: &str) -> Option<(&'static str, Result<Value, String>)> {
        let v: Value = serde_json::from_str(l).ok()?;
        let cmd = self.attente.remove(&v["id"].as_u64()?)?;
        Some((cmd, if v["ok"] == true { Ok(v) } else { Err(v["erreur"].as_str().unwrap_or(t!("demande refusée")).to_owned()) }))
    }

    /// Premier échange, attendu : le programme répond et parle le même contrat.
    pub fn bonjour(&mut self) -> Result<Value, String> {
        let r = self.echange("bonjour", json!({}), Duration::from_secs(10))?;
        match (r["interface"].as_u64(), r["famille"].as_str()) {
            (Some(CONTRAT), Some("charly")) => Ok(r),
            _ => Err(t!("Cette version de l'Interface Charly ne correspond pas à cette version de MakerCraft.").to_owned()),
        }
    }

    /// Demande dont la réponse est attendue, `delai` au plus.
    pub fn echange(&mut self, cmd: &'static str, q: Value, delai: Duration) -> Result<Value, String> {
        self.demander(cmd, q)?;
        let fin = Instant::now() + delai;
        loop {
            match self.lignes.recv_timeout(fin.saturating_duration_since(Instant::now())) {
                Ok(l) => {
                    if let Some((_, r)) = self.lire(&l).filter(|(c, _)| *c == cmd) {
                        return r;
                    }
                }
                Err(RecvTimeoutError::Timeout) => return Err(t!("L'Interface Charly ne répond pas.").to_owned()),
                Err(RecvTimeoutError::Disconnected) => return Err(t!("L'Interface Charly s'est arrêtée (antivirus ?).").to_owned()),
            }
        }
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.demander("quitter", json!({}));
        // entrée fermée : le programme s'arrête de lui-même
        self.entree = None;
        let fin = Instant::now() + Duration::from_millis(800);
        while Instant::now() < fin {
            if matches!(self.enfant.try_wait(), Ok(Some(_))) {
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = self.enfant.kill();
        let _ = self.enfant.wait();
    }
}

/// Clic de la page Options > Machines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Demande {
    Installer,
    Fichier,
    Ouvrir,
    Desinstaller,
}

enum Vue {
    Fermee,
    /// Recherche ou installation en cours, dans un fil.
    Preparation(Receiver<Result<Trouvee, String>>),
    Licence(Box<Prete>),
    Installation(Receiver<Result<String, String>>),
    Message(String, bool),
    Desinstaller,
    /// Programme en cours de lancement, dans un fil : un antivirus peut le retenir.
    Ouverture(Receiver<Result<Outil, String>>),
    Outil(Box<Outil>),
}

/// Écoute et essai avec le programme installé.
struct Outil {
    client: Client,
    version: String,
    avertissement: String,
    ports: Vec<String>,
    pc: String,
    carte: String,
    /// « fermee », « emulateur » ou « ecoute ».
    liaison: String,
    etat: String,
    message: String,
    erreur: bool,
    tic: Instant,
}

pub struct InterfaceCharly {
    vue: Vue,
    installee: Option<Installee>,
    /// Dossier commun pour lequel `installee` a été cherché.
    commun: Option<String>,
    /// Dernière version publiée, connue après une recherche demandée par l'utilisateur.
    publiee: Option<String>,
}

impl Default for InterfaceCharly {
    fn default() -> Self {
        Self { vue: Vue::Fermee, installee: None, commun: None, publiee: None }
    }
}

impl InterfaceCharly {
    /// Relit l'état seulement au premier affichage ou si le dossier commun change.
    pub fn installee(&mut self, commun: &str) -> Option<&Installee> {
        if self.commun.as_deref() != Some(commun) {
            self.installee = chercher(commun);
            self.commun = Some(commun.to_owned());
        }
        self.installee.as_ref()
    }

    /// Version plus récente trouvée par la vérification des mises à jour : le bouton propose alors
    /// de l'installer.
    pub fn annoncer(&mut self, version: &str) {
        if self.publiee.as_deref() != Some(version) {
            self.publiee = Some(version.to_owned());
        }
    }

    /// Bouton de la page Options > Machines : son texte, et s'il est actif.
    pub fn bouton(&mut self, commun: &str) -> (&'static str, bool) {
        let publiee = self.publiee.clone();
        match (self.installee(commun), publiee) {
            (None, _) => (t!("Installer"), true),
            (Some(_), None) => (t!("Rechercher une mise à jour"), true),
            (Some(i), Some(p)) if a_installer(&p, Some(&i.version)) => (t!("Mettre à jour"), true),
            _ => (t!("À jour"), false),
        }
    }

    /// Lecteur des fichiers des Charly, si la version installée sait le faire.
    pub fn lecteur(&mut self, commun: &str) -> Option<Lecteur> {
        self.installee(commun).filter(|i| fichiers_charly::assez_recente(&i.version)).map(|i| Lecteur(i.dossier.join(nom_exe())))
    }

    pub fn demande(&mut self, d: Demande, commun: &str) {
        match d {
            Demande::Installer => {
                let (tx, rx) = channel();
                let version = self.installee(commun).map(|i| i.version.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(derniere(version.as_deref()));
                });
                self.vue = Vue::Preparation(rx);
            }
            Demande::Fichier => {
                if let Some(f) = rfd::FileDialog::new().add_filter(t!("Archive de l'Interface Charly"), &["zip"]).pick_file() {
                    self.vue = match depuis_fichier(&f) {
                        Ok(p) => Vue::Licence(Box::new(p)),
                        Err(e) => Vue::Message(e, true),
                    };
                }
            }
            Demande::Ouvrir => {
                let Some(i) = self.installee(commun).cloned() else { return };
                let (tx, rx) = channel();
                std::thread::spawn(move || {
                    let _ = tx.send(Outil::ouvrir(&i));
                });
                self.vue = Vue::Ouverture(rx);
            }
            Demande::Desinstaller => self.vue = Vue::Desinstaller,
        }
    }

    pub fn ui(&mut self, ctx: &egui::Context, pal: &Palette) {
        // résultats des fils
        let suite = match &self.vue {
            Vue::Fermee => return,
            Vue::Preparation(rx) => rx.try_recv().ok().map(|r| match r {
                Ok(Trouvee::Nouvelle(p)) => {
                    self.publiee = Some(p.fiche.version.clone());
                    Vue::Licence(p)
                }
                Ok(Trouvee::AJour(v)) => {
                    let t = tf!("L'Interface Charly est à jour : la dernière version publiée est la {v}.");
                    self.publiee = Some(v);
                    Vue::Message(t, false)
                }
                Err(e) => Vue::Message(e, true),
            }),
            Vue::Ouverture(rx) => rx.try_recv().ok().map(|r| match r {
                Ok(o) => Vue::Outil(Box::new(o)),
                Err(e) => Vue::Message(e, true),
            }),
            Vue::Installation(rx) => rx.try_recv().ok().map(|r| match r {
                Ok(v) => Vue::Message(tf!("Interface Charly {v} installée. Elle s'ouvre depuis Options > Machines."), false),
                Err(e) => Vue::Message(e, true),
            }),
            _ => None,
        };
        if let Some(v) = suite {
            self.vue = v;
            self.commun = None;
        }
        if matches!(self.vue, Vue::Preparation(_) | Vue::Installation(_) | Vue::Ouverture(_) | Vue::Outil(_)) {
            ctx.request_repaint_after(Duration::from_millis(300));
        }
        let mut suivante = None;
        let mut croix = true;
        let mut fenetre = egui::Window::new(t!("Interface Charly")).resizable(false);
        if let Vue::Outil(o) = &self.vue {
            // on travaille à côté : elle se déplace et se replie ; la croix attend la fin de la liaison
            fenetre = fenetre.id(egui::Id::unique("charly-outil")).pivot(egui::Align2::CENTER_CENTER).default_pos(ctx.content_rect().center());
            if o.liaison == "fermee" {
                fenetre = fenetre.open(&mut croix);
            }
        } else {
            fenetre = fenetre.collapsible(false).anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0]);
        }
        fenetre.show(ctx, |ui| {
            ui.set_width(560.0);
            match &mut self.vue {
                Vue::Fermee => {}
                Vue::Preparation(_) | Vue::Installation(_) | Vue::Ouverture(_) => {
                    let t = match self.vue {
                        Vue::Preparation(_) => t!("Recherche et contrôle de la dernière version..."),
                        Vue::Installation(_) => t!("Installation..."),
                        _ => t!("Lancement de l'Interface Charly..."),
                    };
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(t);
                    });
                }
                Vue::Message(t, erreur) => {
                    ui.label(RichText::new(t.as_str()).color(if *erreur { pal.bad } else { pal.ok }));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if ui.button(t!("Fermer")).clicked() {
                            suivante = Some(Vue::Fermee);
                        }
                        if *erreur && ui.button(t!("Page de l'Interface Charly")).clicked() {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(PAGE));
                        }
                    });
                }
                Vue::Licence(p) => {
                    let v = if p.fiche.version.is_empty() { String::new() } else { format!(" {}", p.fiche.version) };
                    ui.label(RichText::new(tf!("Installer l'Interface Charly{v}")).font(theme::bold(16.0)));
                    ui.label(t!("Programme séparé de MakerCraft, gratuit, en mode expérimental et sans garantie."));
                    if p.verifiee {
                        ui.label(RichText::new(t!("Empreinte SHA-256 vérifiée.")).color(pal.ok));
                    } else {
                        ui.label(RichText::new(t!("Pas de fichier version.json à côté de l'archive : comparer cette empreinte SHA-256 à celle de la page de téléchargement.")).color(pal.orange));
                        ui.label(RichText::new(&p.fiche.sha256).font(theme::mono(11.5)));
                    }
                    ui.add_space(6.0);
                    let licence = p.fichiers.get("LICENCE.md").map(|b| String::from_utf8_lossy(b).into_owned()).unwrap_or_default();
                    ScrollArea::vertical().max_height(280.0).show(ui, |ui| {
                        ui.label(RichText::new(licence).size(12.5));
                    });
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(t!("English translation"), format!("{PAGE}/blob/main/LICENSE-en.md"));
                        ui.hyperlink_to(t!("Pourquoi pas sous GPL"), format!("{PAGE}/blob/main/POURQUOI-PAS-GPL.md"));
                    });
                    ui.checkbox(&mut p.accepte, t!("J'accepte la licence"));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if widgets::button(ui, pal, None, t!("Installer"), Kind::Primary, p.accepte).clicked() {
                            let (tx, rx) = channel();
                            let pret = Prete { fiche: p.fiche.clone(), fichiers: std::mem::take(&mut p.fichiers), verifiee: p.verifiee, accepte: true };
                            std::thread::spawn(move || {
                                let _ = tx.send(installer(&pret));
                            });
                            suivante = Some(Vue::Installation(rx));
                        }
                        if widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked() {
                            suivante = Some(Vue::Fermee);
                        }
                    });
                }
                Vue::Desinstaller => {
                    ui.label(t!("Désinstaller l'Interface Charly de ce poste ? Les journaux déjà enregistrés ne sont pas touchés."));
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if widgets::button(ui, pal, None, t!("Désinstaller"), Kind::Danger, true).clicked() {
                            let d = dossier_local();
                            suivante = Some(match std::fs::remove_dir_all(&d) {
                                Ok(()) => Vue::Message(t!("Interface Charly désinstallée.").to_owned(), false),
                                Err(e) => Vue::Message(format!("{} : {e}", d.display()), true),
                            });
                        }
                        if widgets::button(ui, pal, None, t!("Annuler"), Kind::Plain, true).clicked() {
                            suivante = Some(Vue::Fermee);
                        }
                    });
                }
                Vue::Outil(o) => {
                    if !o.ui(ui, pal) {
                        suivante = Some(Vue::Fermee);
                    }
                }
            }
        });
        if !croix {
            suivante = Some(Vue::Fermee);
        }
        if let Some(v) = suivante {
            if let Vue::Outil(o) = std::mem::replace(&mut self.vue, v) {
                // l'arrêt du programme peut prendre près d'une seconde
                std::thread::spawn(move || drop(o));
            }
            self.commun = None;
        }
    }
}

impl Outil {
    fn ouvrir(i: &Installee) -> Result<Self, String> {
        let mut client = Client::lancer(&i.dossier.join(nom_exe()))?;
        let r = client.bonjour()?;
        client.demander("ports", json!({}))?;
        let t = |k: &str| r[k].as_str().unwrap_or_default().to_owned();
        Ok(Self {
            client,
            version: t("version"),
            avertissement: t("experimental"),
            ports: Vec::new(),
            pc: String::new(),
            carte: String::new(),
            liaison: "fermee".to_owned(),
            etat: String::new(),
            message: String::new(),
            erreur: false,
            tic: Instant::now(),
        })
    }

    fn envoyer(&mut self, cmd: &'static str, q: Value) {
        if let Err(e) = self.client.demander(cmd, q) {
            (self.message, self.erreur) = (e, true);
        }
    }

    fn recevoir(&mut self) {
        while let Ok(l) = self.client.lignes.try_recv() {
            let Some((cmd, r)) = self.client.lire(&l) else { continue };
            let r = match r {
                Ok(r) => r,
                Err(e) => {
                    (self.message, self.erreur) = (e, true);
                    continue;
                }
            };
            match cmd {
                "ports" => self.ports = r["ports"].as_array().into_iter().flatten().filter_map(|p| p["nom"].as_str().map(str::to_owned)).collect(),
                "ouvrir" => self.liaison = r["mode"].as_str().unwrap_or("fermee").to_owned(),
                "fermer" => self.liaison = "fermee".to_owned(),
                "etat" | "essai" => {
                    self.etat = match r["liaison"].as_str() {
                        Some("ecoute") => {
                            tf!("{} paquets : {} octets du PC, {} octets de la carte", r["paquets"], r["octets_pc"], r["octets_carte"])
                        }
                        Some("emulateur") => {
                            let p: Vec<String> = r["position_mm"]
                                .as_array()
                                .into_iter()
                                .flatten()
                                .filter_map(Value::as_f64)
                                .map(|v| makercraft_langue::decimale(&format!("{v:.2}")))
                                .collect();
                            tf!("Position simulée : {} mm", p.join(" ; "))
                        }
                        _ => String::new(),
                    };
                    if let Some(c) = r["coupure"].as_str() {
                        (self.message, self.erreur) = (tf!("Écoute coupée : {c}"), true);
                    }
                }
                "journal" => (self.message, self.erreur) = (tf!("Journal enregistré : {}", r["fichier"].as_str().unwrap_or_default()), false),
                _ => {}
            }
        }
    }

    /// Faux quand la fenêtre se ferme.
    fn ui(&mut self, ui: &mut egui::Ui, pal: &Palette) -> bool {
        self.recevoir();
        let ouverte = self.liaison != "fermee";
        if ouverte && self.tic.elapsed() > Duration::from_millis(500) {
            self.tic = Instant::now();
            self.envoyer("etat", json!({}));
        }
        let mut garder = true;
        ui.label(RichText::new(tf!("Version {}", self.version)).color(pal.weak));
        ui.label(RichText::new(&self.avertissement).size(12.5).color(pal.orange));
        ui.add_space(6.0);
        ui.label(RichText::new(t!("Écouter GPilote et la machine")).font(theme::bold(14.0)));
        ui.label(RichText::new(t!("Deux adaptateurs série sur un câble en Y, l'un sur ce qu'émet le PC, l'autre sur ce qu'émet la carte. Rien n'est émis vers la machine.")).size(12.5).color(pal.weak));
        ui.horizontal(|ui| {
            for (nom, v) in [("PC", &mut self.pc), (t!("Carte"), &mut self.carte)] {
                ui.label(nom);
                ui.add_enabled_ui(!ouverte, |ui| {
                    ComboBox::from_id_salt(("charly-port", nom))
                        .width(110.0)
                        .selected_text(if v.is_empty() { "choisir" } else { v.as_str() })
                        .show_ui(ui, |ui| {
                            for p in &self.ports {
                                ui.selectable_value(v, p.clone(), p);
                            }
                        });
                });
            }
            if ui.add_enabled(!ouverte, egui::Button::new(t!("Actualiser"))).clicked() {
                self.envoyer("ports", json!({}));
            }
        });
        ui.horizontal(|ui| {
            let prets = !ouverte && !self.pc.is_empty() && !self.carte.is_empty() && self.pc != self.carte;
            if widgets::button(ui, pal, None, t!("Écouter"), Kind::Component, prets).clicked() {
                self.message.clear();
                self.envoyer("ouvrir", json!({"mode": "ecoute", "pc": self.pc, "carte": self.carte}));
            }
            if widgets::button(ui, pal, None, t!("Essai sans machine"), Kind::Plain, !ouverte)
                .on_hover_text(t!("Prise d'origine et 10 mm en X sur une carte simulée : aucun port ouvert"))
                .clicked()
            {
                self.message.clear();
                self.envoyer("ouvrir", json!({"mode": "emulateur"}));
                self.envoyer("essai", json!({}));
            }
            if widgets::button(ui, pal, None, t!("Arrêter"), Kind::Plain, ouverte).clicked() {
                self.envoyer("fermer", json!({}));
            }
        });
        if !self.etat.is_empty() {
            ui.label(&self.etat);
        }
        if !self.message.is_empty() {
            ui.label(RichText::new(&self.message).color(if self.erreur { pal.bad } else { pal.ok }));
        }
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            if widgets::button(ui, pal, None, t!("Enregistrer le journal"), Kind::Plain, !self.etat.is_empty()).clicked()
                && let Some(f) = rfd::FileDialog::new().add_filter(t!("Journal"), &["txt"]).set_file_name("charly-trames.txt").save_file()
            {
                self.envoyer("journal", json!({"fichier": f.display().to_string()}));
            }
            if widgets::button(ui, pal, None, t!("Fermer"), Kind::Plain, !ouverte).on_disabled_hover_text(t!("Arrêter d'abord la liaison")).clicked() {
                garder = false;
            }
        });
        garder
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn archive(noms: &[&str]) -> Vec<u8> {
        let mut z = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for n in noms {
            let ok = z.start_file(*n, zip::write::SimpleFileOptions::default()).is_ok() && z.write_all(b"contenu").is_ok();
            assert!(ok, "{n}");
        }
        z.finish().map(Cursor::into_inner).unwrap_or_default()
    }

    #[test]
    fn archive_et_empreinte() {
        let zip = archive(&["../../charly-interface.exe", "dossier/LICENCE.md", "autre.dll"]);
        let bonne = Fiche { interface: 1, version: "0.1.0".into(), archive: String::new(), sha256: empreinte(&zip).to_uppercase() };
        let Ok(p) = preparer(&zip, Some(bonne.clone())) else { panic!("archive bonne") };
        assert!(p.verifiee && !p.accepte);
        // ni chemin ni fichier inattendu
        assert_eq!(p.fichiers.keys().map(String::as_str).collect::<Vec<_>>(), ["LICENCE.md", "charly-interface.exe"]);
        assert!(preparer(&zip, Some(Fiche { sha256: "0".repeat(64), ..bonne.clone() })).is_err_and(|e| e.contains("empreinte")));
        assert!(preparer(&zip, Some(Fiche { interface: 2, ..bonne })).is_err_and(|e| e.contains("contrat 2")));
        assert!(preparer(&zip, None).is_ok_and(|p| !p.verifiee && p.fiche.sha256 == empreinte(&zip)));
        assert!(preparer(&archive(&["LICENCE.md"]), None).is_err());
        assert!(preparer(b"pas un zip", None).is_err());
    }

    #[test]
    fn fiche_de_version_et_adresses() {
        let t = format!("\u{feff}{{\"interface\":1,\"version\":\"0.1.0\",\"archive\":\"{PREFIXE}v0.1.0/x.zip\",\"sha256\":\"{}\"}}", "a".repeat(64));
        assert!(Fiche::lire(&t).is_ok_and(|f| f.version == "0.1.0"));
        assert!(Fiche::lire("{\"version\":\"1\"}").is_err());
        let rel = |url: &str| {
            format!("[{{\"draft\":true}},{{\"draft\":false,\"assets\":[{{\"name\":\"version.json\",\"browser_download_url\":\"{url}\"}}]}}]")
        };
        assert!(adresse_fiche(&rel(&format!("{PREFIXE}v1/version.json"))).is_ok());
        assert!(adresse_fiche(&rel("https://exemple.fr/version.json")).is_err());
        assert!(adresse_fiche("[]").is_err_and(|e| e.contains("Aucune version")));
    }

    #[test]
    fn le_bouton_suit_la_version_installee() {
        let mut c = InterfaceCharly { commun: Some(String::new()), ..InterfaceCharly::default() };
        assert_eq!(c.bouton(""), ("Installer", true));
        c.installee = Some(Installee { dossier: PathBuf::new(), version: "0.2.0".to_owned(), commun: false });
        assert_eq!(c.bouton(""), ("Rechercher une mise à jour", true));
        c.publiee = Some("0.2.0".to_owned());
        assert_eq!(c.bouton(""), ("À jour", false));
        c.publiee = Some("0.3.0".to_owned());
        assert_eq!(c.bouton(""), ("Mettre à jour", true));
        // une version plus récente que celle publiée ne redescend pas, une version inconnue se remplace
        assert!(!a_installer("0.2.0", Some("0.3.0")));
        assert!(a_installer("0.2.0", Some("")) && a_installer("0.2.0", None));
    }

    /// « Ouvrir » rend la main tout de suite, même si le programme ne démarre pas.
    #[test]
    fn ouvrir_n_attend_pas_le_programme() {
        let mut c = InterfaceCharly { commun: Some(String::new()), ..InterfaceCharly::default() };
        c.installee = Some(Installee { dossier: PathBuf::from("dossier-absent"), version: "0.2.0".to_owned(), commun: false });
        c.demande(Demande::Ouvrir, "");
        let Vue::Ouverture(rx) = &c.vue else { panic!("lancement attendu dans un fil") };
        assert!(rx.recv_timeout(Duration::from_secs(20)).is_ok_and(|r| r.is_err()));
    }

    /// Dialogue réel avec l'Interface, si son chemin est donné (elle n'est pas dans ce dépôt).
    #[test]
    fn dialogue_avec_le_programme() {
        let Some(exe) = std::env::var_os("CHARLY_INTERFACE_EXE") else { return };
        let mut c = Client::lancer(Path::new(&exe)).unwrap_or_else(|e| panic!("{e}"));
        assert!(c.bonjour().is_ok());
        for (cmd, q) in [("ouvrir", json!({"mode": "emulateur"})), ("essai", json!({}))] {
            assert!(c.demander(cmd, q).is_ok());
            let Ok(l) = c.lignes.recv_timeout(Duration::from_secs(5)) else { panic!("pas de réponse à {cmd}") };
            assert!(c.lire(&l).is_some_and(|(k, r)| k == cmd && r.is_ok()), "{l}");
        }
    }
}
