//! « Mon espace de rangement » (t013) : un dossier synchronisé, ou un espace WebDAV (Nuage
//! apps.education, Nextcloud, kDrive, NAS). Les échanges se font dans un fil, à la demande.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, TryRecvError, channel};

use eframe::egui::{self, RichText, ScrollArea, Ui};
use makercraft_langue::{t, tc, tf};
use makercraft_assistant_reception::apercu::Apercu;
use makercraft_assistant_ui::{Aide, Assistant, Etape, Style, champs};
use makercraft_classe::stockage::{self, Espace, WebDav};
use serde::{Deserialize, Serialize};

use crate::prefs::Prefs;

/// Travail fait à côté de l'interface, dont on attend le résultat.
pub struct Tache<T>(Option<Receiver<T>>);

impl<T> Default for Tache<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Send + 'static> Tache<T> {
    pub fn lancer(&mut self, ctx: &egui::Context, f: impl FnOnce() -> T + Send + 'static) {
        let (tx, rx) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(f());
            ctx.request_repaint();
        });
        self.0 = Some(rx);
    }

    pub fn en_cours(&self) -> bool {
        self.0.is_some()
    }

    /// Résultat, une seule fois, quand il est là.
    pub fn finie(&mut self) -> Option<T> {
        match self.0.as_ref()?.try_recv() {
            Ok(t) => {
                self.0 = None;
                Some(t)
            }
            Err(TryRecvError::Disconnected) => {
                self.0 = None;
                None
            }
            Err(TryRecvError::Empty) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ReglagesEspace {
    /// Espace WebDAV ; sinon, un dossier du poste.
    pub en_ligne: bool,
    pub dossier: String,
    pub adresse: String,
    pub identifiant: String,
}

impl ReglagesEspace {
    pub fn regle(&self) -> bool {
        if self.en_ligne { !self.adresse.trim().is_empty() && !self.identifiant.trim().is_empty() } else { !self.dossier.trim().is_empty() }
    }

    /// Espace prêt à servir ; le mot de passe vient du coffre de Windows.
    pub fn ouvrir(&self) -> Result<Espace, String> {
        if !self.regle() {
            return Err(t!("l'espace de rangement n'est pas encore réglé").into());
        }
        if !self.en_ligne {
            return Ok(Espace::Dossier(PathBuf::from(self.dossier.trim())));
        }
        let mot = stockage::mot_range(&self.adresse, &self.identifiant).ok_or(t!("le mot de passe d'application n'est pas enregistré sur ce poste"))?;
        WebDav::new(&self.adresse, &self.identifiant, &mot).map(Espace::WebDav)
    }
}

/// Réglage de l'espace, partagé entre cette fenêtre et celle de la classe.
#[derive(Default)]
pub struct Connexion {
    pub r: ReglagesEspace,
    mot: String,
    essai: Tache<Result<usize, String>>,
    pub message: Option<Result<String, String>>,
    guide: Option<Apercu>,
}

impl Connexion {
    pub fn new(r: ReglagesEspace) -> Self {
        Self { r, ..Self::default() }
    }

    pub fn ui(&mut self, ui: &mut Ui, st: &Style) {
        if let Some(r) = self.essai.finie() {
            self.message = Some(match r {
                Ok(0) => Ok(t!("Connexion réussie, tous les dossiers sont en place.").into()),
                Ok(n) => Ok(tf!("Connexion réussie, {n} dossier(s) créé(s).")),
                Err(e) => Err(tf!("Échec : {e}.")),
            });
        }
        champs::groupe(ui, st, t!("Où ranger les projets"), |ui| {
            champs::ligne(ui, st, tc!("espace", "Rangement"), |ui| {
                champs::coche(ui, st, &mut self.r.en_ligne, t!("Espace en ligne (WebDAV)"), t!("Dossier du poste ou synchronisé"))
            });
            if self.r.en_ligne {
                champs::ligne(ui, st, t!("Adresse WebDAV"), |ui| {
                    champs::texte(ui, &mut self.r.adresse, "https://nuageXX.apps.education.fr/remote.php/dav/files/identifiant", 420.0)
                });
                champs::ligne(ui, st, t!("Identifiant"), |ui| champs::texte(ui, &mut self.r.identifiant, "identifiant", 200.0));
                champs::ligne(ui, st, t!("Mot de passe d'application"), |ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.mot).password(true).hint_text(t!("laisser vide pour garder l'ancien")).desired_width(260.0),
                    )
                });
                champs::note(
                    ui,
                    st,
                    t!("Un mot de passe d'application se crée dans les paramètres de sécurité du Nuage, et se révoque au même endroit. MakerCraft le range dans le coffre de Windows, jamais dans ses fichiers."),
                );
            } else {
                champs::ligne(ui, st, t!("Dossier"), |ui| {
                    champs::texte(ui, &mut self.r.dossier, t!("dossier MakerCraft"), 340.0);
                    if champs::bouton(ui, st, t!("Choisir..."), false, true).clicked()
                        && let Some(d) = rfd::FileDialog::new().set_title(t!("Dossier de rangement")).pick_folder()
                    {
                        self.r.dossier = d.display().to_string();
                    }
                });
                champs::note(ui, st, t!("Un dossier suivi par le logiciel du Nuage, de Nextcloud ou de kDrive se synchronise tout seul."));
            }
        });
        let libre = self.r.regle() && !self.essai.en_cours();
        if champs::bouton(ui, st, if self.essai.en_cours() { t!("Connexion...") } else { t!("Tester la connexion") }, true, libre).clicked() {
            self.message = None;
            let range =
                if self.mot.is_empty() || !self.r.en_ligne { Ok(()) } else { stockage::ranger_mot(&self.r.adresse, &self.r.identifiant, &self.mot) };
            self.mot.clear();
            match range.and_then(|()| self.r.ouvrir()) {
                Ok(e) => self.essai.lancer(ui.ctx(), move || e.preparer()),
                Err(e) => self.message = Some(Err(tf!("Échec : {e}."))),
            }
        }
        dire(ui, st, self.message.as_ref());
        if self.r.en_ligne && champs::bouton(ui, st, t!("Mode d'emploi à imprimer"), false, true).clicked() {
            let logiciel = tf!("MakerCraft {}", crate::about::version_label());
            match makercraft_fiches::guide_nuage(&crate::ateliers::machines::equip::today(), &makercraft_fiches::Reglages::default(), &logiciel) {
                Ok(d) => self.guide = Some(Apercu::new(ui.ctx(), t!("Mode d'emploi"), t!("Ranger ses projets dans le Nuage"), d, true)),
                Err(e) => self.message = Some(Err(tf!("Mode d'emploi non produit : {e}"))),
            }
        }
        let ctx = ui.ctx().clone();
        if self.guide.as_mut().is_some_and(|g| !g.show(&ctx, st)) {
            self.guide = None;
        }
    }
}

/// Résultat d'une action, sous les boutons.
pub fn dire(ui: &mut Ui, st: &Style, m: Option<&Result<String, String>>) {
    match m {
        Some(Ok(t)) => champs::note(ui, st, t),
        Some(Err(t)) => champs::alerte(ui, st, t),
        None => {}
    }
}

enum Fait {
    Liste(Result<Vec<String>, String>),
    Recu(Result<PathBuf, String>),
    Envoye(Result<String, String>),
}

/// Fenêtre « Mon espace de rangement ».
pub struct Rangement {
    pub connexion: Connexion,
    /// Projet ouvert dans MakerCraft : nom de fichier et contenu.
    projet: Option<(String, Vec<u8>)>,
    liste: Option<Vec<String>>,
    tache: Tache<Fait>,
    message: Option<Result<String, String>>,
    remplacer: bool,
    /// Projet reçu, à ouvrir.
    pub ouvrir: Option<PathBuf>,
}

impl Rangement {
    pub fn new(r: &ReglagesEspace, projet: Option<(String, Vec<u8>)>) -> Self {
        Self { connexion: Connexion::new(r.clone()), projet, liste: None, tache: Tache::default(), message: None, remplacer: false, ouvrir: None }
    }

    fn faire(&mut self, ctx: &egui::Context, f: impl FnOnce(Espace) -> Fait + Send + 'static) {
        match self.connexion.r.ouvrir() {
            Ok(e) => {
                self.message = None;
                self.tache.lancer(ctx, move || f(e));
            }
            Err(e) => self.message = Some(Err(format!("{e}."))),
        }
    }

    fn projets(&mut self, ui: &mut Ui, st: &Style) {
        let ctx = ui.ctx().clone();
        match self.tache.finie() {
            Some(Fait::Liste(Ok(l))) => self.liste = Some(l.into_iter().filter(|n| n.ends_with(".mkc")).collect()),
            Some(Fait::Recu(Ok(p))) => self.ouvrir = Some(p),
            Some(Fait::Envoye(Ok(n))) => {
                self.message = Some(Ok(tf!("« {n} » est dans l'espace de rangement.")));
                let l = self.liste.get_or_insert_default();
                if !l.contains(&n) {
                    l.push(n);
                    l.sort();
                }
                self.remplacer = false;
            }
            Some(Fait::Liste(Err(e)) | Fait::Recu(Err(e)) | Fait::Envoye(Err(e))) => {
                self.liste.get_or_insert_default();
                self.message = Some(Err(format!("{e}.")));
            }
            None => {}
        }
        if self.liste.is_none() && !self.tache.en_cours() && self.message.is_none() {
            self.faire(&ctx, |e| Fait::Liste(e.liste(t!("Projets"))));
        }
        let libre = !self.tache.en_cours();
        if let Some((nom, b)) = self.projet.clone() {
            let existe = self.liste.as_ref().is_some_and(|l| l.contains(&nom));
            champs::groupe(ui, st, t!("Projet ouvert"), |ui| {
                ui.label(&nom);
                if existe {
                    champs::ligne(ui, st, t!("Un projet porte déjà ce nom"), |ui| {
                        champs::coche(ui, st, &mut self.remplacer, t!("Le remplacer"), t!("Le garder"))
                    });
                }
                if champs::bouton(ui, st, t!("Envoyer dans l'espace"), true, libre && self.liste.is_some() && (!existe || self.remplacer)).clicked() {
                    self.faire(&ctx, move |e| Fait::Envoye(e.ecrire(&format!("Projets/{nom}"), &b).map(|()| nom)));
                }
            });
        }
        let mut prendre = None;
        champs::groupe(ui, st, t!("Projets rangés"), |ui| {
            if self.tache.en_cours() {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(t!("Échange en cours..."));
                });
            }
            match &self.liste {
                Some(l) if l.is_empty() => champs::note(ui, st, t!("Aucun projet pour l'instant.")),
                Some(l) => {
                    ScrollArea::vertical().max_height(220.0).auto_shrink([false, true]).show(ui, |ui| {
                        for n in l {
                            ui.horizontal(|ui| {
                                if champs::bouton(ui, st, t!("Ouvrir"), false, libre).clicked() {
                                    prendre = Some(n.clone());
                                }
                                ui.label(RichText::new(n));
                            });
                        }
                    });
                }
                None => {}
            }
        });
        champs::note(ui, st, t!("Un projet ouvert d'ici est une copie sur ce poste : après l'avoir enregistré, renvoyez-le dans l'espace."));
        if let Some(n) = prendre {
            self.faire(&ctx, move |e| Fait::Recu(recevoir(&e, t!("Projets"), &n)));
        }
        dire(ui, st, self.message.as_ref());
    }
}

/// Copie sur le poste un projet de l'espace, sans écraser une copie déjà là.
pub fn recevoir(e: &Espace, dossier: &str, nom: &str) -> Result<PathBuf, String> {
    let b = e.lire(&format!("{dossier}/{nom}"))?;
    let d = Prefs::dir().join("recus");
    std::fs::create_dir_all(&d).map_err(|x| x.to_string())?;
    let base = makercraft_classe::nom_de_fichier(nom.trim_end_matches(".mkc"));
    let libre = |i: u32| d.join(if i == 1 { format!("{base}.mkc") } else { format!("{base}-{i}.mkc") });
    let p = (1..).map(libre).find(|p| std::fs::read(p).map_or(true, |x| x == b)).ok_or(t!("dossier plein"))?;
    std::fs::write(&p, b).map_err(|x| format!("{} : {x}", p.display()))?;
    Ok(p)
}

impl Assistant for Rangement {
    fn titre(&self) -> String {
        t!("Mon espace de rangement").into()
    }

    fn etapes(&self) -> Vec<Etape> {
        vec![Etape::new("projets", t!("Projets"), self.connexion.r.regle()), Etape::new("connexion", t!("Connexion"), true)]
    }

    fn etapes_libres(&self) -> bool {
        true
    }

    fn consigne(&self, etape: &str) -> String {
        match etape {
            "projets" => t!("Ouvrir un projet rangé, ou y envoyer celui qui est ouvert."),
            _ => t!("L'espace reste le vôtre : MakerCraft ne passe par aucun serveur à lui."),
        }
        .into()
    }

    fn contenu(&mut self, ui: &mut Ui, etape: &str, st: &Style) {
        if etape == "projets" {
            self.projets(ui, st);
        } else {
            let avant = self.connexion.r.clone();
            self.connexion.ui(ui, st);
            if avant != self.connexion.r {
                (self.liste, self.message) = (None, None);
            }
        }
    }

    fn aide(&self, _etape: &str) -> Aide {
        Aide {
            texte: t!("La fiche « Ranger ses projets dans le Nuage » montre où trouver l'adresse WebDAV et le mot de passe d'application.").into(),
            page: Some(crate::aide::url("classe.webdav")),
        }
    }

    fn libelle_fin(&self) -> String {
        t!("Fermer").into()
    }

    fn terminer(&mut self) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_project_comes_back_from_a_folder() {
        let d = std::env::temp_dir().join(format!("mc-espace-{}", std::process::id()));
        let r = ReglagesEspace { dossier: d.display().to_string(), ..ReglagesEspace::default() };
        assert!(r.regle() && !ReglagesEspace { en_ligne: true, ..r.clone() }.regle());
        let e = r.ouvrir().unwrap_or_else(|e| panic!("{e}"));
        e.preparer().unwrap_or_else(|e| panic!("{e}"));
        e.ecrire("Projets/a b.mkc", b"1").unwrap_or_else(|e| panic!("{e}"));
        let p = recevoir(&e, "Projets", "a b.mkc").unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(recevoir(&e, "Projets", "a b.mkc"), Ok(p.clone()));
        // une copie locale modifiée n'est pas écrasée
        std::fs::write(&p, b"2").unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(recevoir(&e, "Projets", "a b.mkc"), Ok(p));
        let _ = std::fs::remove_dir_all(d);
    }
}
