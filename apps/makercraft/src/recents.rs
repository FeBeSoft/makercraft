//! Fichiers récents : ceux qui ont disparu du disque quittent la liste d'eux-mêmes.
//!
//! La recherche se fait dans un fil à part : un dossier réseau lent ne gèle pas la fenêtre. Un
//! fichier sur une clé débranchée ou un lecteur réseau absent reste dans la liste.

use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, TryRecvError, channel};
use std::time::{Duration, Instant};

use eframe::egui::Context;

/// Temps entre deux vérifications tant que la liste est sous les yeux.
const PAUSE: Duration = Duration::from_secs(5);

/// Le fichier n'existe plus alors que son lecteur est bien là.
fn disparu(p: &Path) -> bool {
    matches!(p.try_exists(), Ok(false)) && p.ancestors().last().is_some_and(|r| r.try_exists().unwrap_or(false))
}

#[derive(Default)]
pub struct Veille {
    reponse: Option<Receiver<Vec<PathBuf>>>,
    derniere: Option<Instant>,
}

impl Veille {
    /// Fichiers disparus depuis la dernière vérification. Vérifie au démarrage, puis tant que
    /// `visible`.
    pub fn disparus(&mut self, ctx: &Context, visible: bool, liste: &[PathBuf]) -> Vec<PathBuf> {
        if let Some(rx) = &self.reponse {
            return match rx.try_recv() {
                Ok(l) => {
                    self.reponse = None;
                    l
                }
                Err(TryRecvError::Empty) => Vec::new(),
                Err(TryRecvError::Disconnected) => {
                    self.reponse = None;
                    Vec::new()
                }
            };
        }
        let due = self.derniere.is_none_or(|t| visible && t.elapsed() >= PAUSE);
        if due && !liste.is_empty() {
            self.derniere = Some(Instant::now());
            let (tx, rx) = channel();
            let (liste, ctx) = (liste.to_vec(), ctx.clone());
            std::thread::spawn(move || {
                let _ = tx.send(liste.into_iter().filter(|p| disparu(p)).collect());
                ctx.request_repaint();
            });
            self.reponse = Some(rx);
        }
        if visible {
            ctx.request_repaint_after(PAUSE);
        }
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_deleted_file_goes_but_a_missing_drive_keeps_its_files() {
        let d = std::env::temp_dir().join(format!("makercraft-recents-{}.mkc", std::process::id()));
        std::fs::write(&d, "x").unwrap_or_else(|e| panic!("{e}"));
        assert!(!disparu(&d));
        std::fs::remove_file(&d).unwrap_or_else(|e| panic!("{e}"));
        assert!(disparu(&d));
        // lecteur absent, ou chemin sans racine : on ne sait pas, on garde
        assert!(!disparu(Path::new("essai/sans-racine.mkc")));
        assert!(!disparu(Path::new(if cfg!(windows) { r"\\serveur-absent\partage\a.mkc" } else { "clef/a.mkc" })));
    }
}
