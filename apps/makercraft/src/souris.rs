//! Gestes de souris des vues 3D (t415) : quelques logiciels connus, un profil personnel, le sens et la
//! vitesse de la molette. À l'origine, le profil personnel, rempli avec les gestes de CATIA.
//!
//! Le bouton gauche, seul puis avec Maj, tourne et déplace toujours quand aucun geste du profil ne s'en
//! sert : un pavé tactile n'a pas de molette à enfoncer.

use std::cell::Cell;

use makercraft_langue::t;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum Profil {
    Catia,
    SolidWorks,
    Fusion,
    Tinkercad,
    Blender,
    /// Bouton gauche et bouton droit, sans la molette.
    Simple,
    #[default]
    Perso,
}

impl Profil {
    pub const ALL: [Self; 7] = [Self::Catia, Self::SolidWorks, Self::Fusion, Self::Tinkercad, Self::Blender, Self::Simple, Self::Perso];

    pub fn label(self) -> &'static str {
        match self {
            Self::Catia => "CATIA",
            Self::SolidWorks => "SolidWorks",
            Self::Fusion => "Fusion",
            Self::Tinkercad => "Tinkercad",
            Self::Blender => "Blender",
            Self::Simple => t!("Deux boutons"),
            Self::Perso => t!("Personnel"),
        }
    }

    /// Tourner, déplacer, zoomer ; `None` pour le profil personnel.
    fn gestes(self) -> Option<[Geste; 3]> {
        use Geste::{Aucun, CtrlMilieu, Droit, Gauche, MajMilieu, Milieu, MilieuClicDroit, MilieuDroit};
        Some(match self {
            Self::Catia => [MilieuDroit, Milieu, MilieuClicDroit],
            Self::SolidWorks => [Milieu, CtrlMilieu, MajMilieu],
            Self::Fusion => [MajMilieu, Milieu, Aucun],
            Self::Tinkercad => [Droit, Milieu, Aucun],
            Self::Blender => [Milieu, MajMilieu, CtrlMilieu],
            Self::Simple => [Gauche, Droit, Aucun],
            Self::Perso => return None,
        })
    }
}

/// Bouton tenu pendant qu'on glisse.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Geste {
    Aucun,
    Gauche,
    MajGauche,
    CtrlGauche,
    Droit,
    MajDroit,
    CtrlDroit,
    Milieu,
    MajMilieu,
    CtrlMilieu,
    /// Molette et bouton droit tenus ensemble.
    MilieuDroit,
    /// Molette tenue, un clic droit bref, puis glisser.
    MilieuClicDroit,
}

impl Geste {
    pub const ALL: [Self; 12] = [
        Self::Aucun,
        Self::Gauche,
        Self::MajGauche,
        Self::CtrlGauche,
        Self::Droit,
        Self::MajDroit,
        Self::CtrlDroit,
        Self::Milieu,
        Self::MajMilieu,
        Self::CtrlMilieu,
        Self::MilieuDroit,
        Self::MilieuClicDroit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Aucun => t!("aucun geste"),
            Self::Gauche => t!("bouton gauche"),
            Self::MajGauche => t!("Maj + bouton gauche"),
            Self::CtrlGauche => t!("Ctrl + bouton gauche"),
            Self::Droit => t!("bouton droit"),
            Self::MajDroit => t!("Maj + bouton droit"),
            Self::CtrlDroit => t!("Ctrl + bouton droit"),
            Self::Milieu => t!("molette enfoncée"),
            Self::MajMilieu => t!("Maj + molette enfoncée"),
            Self::CtrlMilieu => t!("Ctrl + molette enfoncée"),
            Self::MilieuDroit => t!("molette + bouton droit tenus"),
            Self::MilieuClicDroit => t!("molette tenue + clic droit bref"),
        }
    }

    /// Le bouton seul, quand la touche tenue avec lui ne sert à rien dans le profil.
    fn simple(self) -> Self {
        match self {
            Self::MajGauche | Self::CtrlGauche => Self::Gauche,
            Self::MajDroit | Self::CtrlDroit => Self::Droit,
            Self::MajMilieu | Self::CtrlMilieu | Self::MilieuDroit | Self::MilieuClicDroit => Self::Milieu,
            g => g,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Souris {
    pub profil: Profil,
    /// Profil personnel : tourner, déplacer, zoomer.
    pub perso: [Geste; 3],
    /// Molette dans l'autre sens.
    pub inverser: bool,
    /// Vitesse du zoom, 1 d'origine.
    pub vitesse: f32,
}

impl Default for Souris {
    fn default() -> Self {
        Self { profil: Profil::Perso, perso: [Geste::MilieuDroit, Geste::Milieu, Geste::MilieuClicDroit], inverser: false, vitesse: 1.0 }
    }
}

thread_local! {
    static COURANTE: Cell<Souris> = Cell::new(Souris::default());
}

pub fn activer(s: Souris) {
    COURANTE.set(s);
}

pub fn courante() -> Souris {
    COURANTE.get()
}

impl Souris {
    pub fn gestes(&self) -> [Geste; 3] {
        self.profil.gestes().unwrap_or(self.perso)
    }

    /// Défilement de la molette, au sens et à la vitesse choisis.
    pub fn molette(&self, defile: f32) -> f64 {
        f64::from(defile * self.vitesse.clamp(0.1, 5.0)) * if self.inverser { -1.0 } else { 1.0 }
    }

    /// Le bouton gauche tourne-t-il aussi, en plus du geste du profil ?
    pub fn gauche_libre(&self) -> bool {
        !self.gestes().contains(&Geste::Gauche)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Tourner,
    Deplacer,
    Zoomer,
}

/// Boutons et touches tenus à cette image, et chemin fait depuis la précédente.
#[derive(Debug, Clone, Copy, Default)]
pub struct Etat {
    pub gauche: bool,
    pub milieu: bool,
    pub droit: bool,
    pub maj: bool,
    pub ctrl: bool,
    pub chemin: f32,
    /// Secondes.
    pub t: f64,
}

/// Suit un geste, de l'appui au relâché.
#[derive(Debug, Clone, Default)]
pub struct Suivi {
    /// Bouton droit enfoncé pendant que la molette est tenue : depuis quand, et chemin fait.
    droit: Option<(f64, f32)>,
    /// Un clic droit bref a eu lieu, la molette est toujours tenue.
    clic: bool,
}

impl Suivi {
    const BREF: f64 = 0.3;
    const TREMBLE: f32 = 6.0;

    pub fn action(&mut self, e: Etat, s: &Souris) -> Option<Action> {
        if !e.milieu {
            *self = Self::default();
        } else if e.droit {
            self.clic = false;
            self.droit.get_or_insert((e.t, 0.0)).1 += e.chemin;
        } else if let Some((debut, chemin)) = self.droit.take() {
            self.clic = e.t - debut <= Self::BREF && chemin <= Self::TREMBLE;
        }
        let touche = |seul, maj, ctrl| if e.maj { maj } else if e.ctrl { ctrl } else { seul };
        let geste = match (e.gauche, e.milieu, e.droit) {
            (_, true, true) => Geste::MilieuDroit,
            (_, true, false) if self.clic => Geste::MilieuClicDroit,
            (_, true, false) => touche(Geste::Milieu, Geste::MajMilieu, Geste::CtrlMilieu),
            (_, false, true) => touche(Geste::Droit, Geste::MajDroit, Geste::CtrlDroit),
            (true, false, false) => touche(Geste::Gauche, Geste::MajGauche, Geste::CtrlGauche),
            _ => return None,
        };
        let g = s.gestes();
        let cherche = |x: Geste| [Action::Tourner, Action::Deplacer, Action::Zoomer].into_iter().zip(g).find(|(_, y)| *y == x).map(|(a, _)| a);
        cherche(geste).or_else(|| (geste == Geste::MajGauche && s.gauche_libre()).then_some(Action::Deplacer)).or_else(|| cherche(geste.simple())).or_else(|| {
            (geste.simple() == Geste::Gauche).then_some(Action::Tourner)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catia_turns_pans_and_zooms_with_the_wheel_button() {
        let (s, mut suivi) = (Souris::default(), Suivi::default());
        // le profil personnel d'origine est une copie de celui de CATIA
        assert_eq!((s.profil, Some(s.perso)), (Profil::Perso, Profil::Catia.gestes()));
        let e = |milieu, droit, chemin, t| Etat { milieu, droit, chemin, t, ..Etat::default() };
        assert_eq!(suivi.action(e(true, false, 5.0, 0.0), &s), Some(Action::Deplacer));
        // bouton droit gardé : on tourne ; relâché après un moment : on déplace de nouveau
        assert_eq!(suivi.action(e(true, true, 9.0, 0.1), &s), Some(Action::Tourner));
        assert_eq!(suivi.action(e(true, true, 9.0, 0.9), &s), Some(Action::Tourner));
        assert_eq!(suivi.action(e(true, false, 1.0, 1.0), &s), Some(Action::Deplacer));
        // clic droit bref : on zoome jusqu'au relâché de la molette
        suivi.action(e(true, true, 0.0, 2.0), &s);
        assert_eq!(suivi.action(e(true, false, 0.0, 2.1), &s), Some(Action::Zoomer));
        assert_eq!(suivi.action(e(true, false, 40.0, 5.0), &s), Some(Action::Zoomer));
        assert_eq!(suivi.action(e(false, false, 0.0, 6.0), &s), None);
        assert_eq!(suivi.action(e(true, false, 4.0, 7.0), &s), Some(Action::Deplacer));
    }

    #[test]
    fn every_profile_can_turn_and_pan_even_with_the_left_button_only() {
        for profil in Profil::ALL {
            let s = Souris { profil, ..Souris::default() };
            let g = s.gestes();
            assert!(g[0] != g[1] && g[1] != g[2] && g[0] != Geste::Aucun && g[1] != Geste::Aucun, "{profil:?}");
            let gauche = Etat { gauche: true, ..Etat::default() };
            assert_eq!(Suivi::default().action(gauche, &s), Some(Action::Tourner), "{profil:?}");
        }
        let sw = Souris { profil: Profil::SolidWorks, ..Souris::default() };
        let ctrl = Etat { milieu: true, ctrl: true, ..Etat::default() };
        assert_eq!(Suivi::default().action(ctrl, &sw), Some(Action::Deplacer));
        let maj = Etat { gauche: true, maj: true, ..Etat::default() };
        assert_eq!(Suivi::default().action(maj, &sw), Some(Action::Deplacer));
    }

    #[test]
    fn the_wheel_can_be_reversed() {
        let s = Souris { inverser: true, vitesse: 2.0, ..Souris::default() };
        assert_eq!(s.molette(10.0), -20.0);
        // un ancien fichier de préférences n'a pas ce réglage
        assert_eq!(serde_json::from_str::<Souris>("{}").ok(), Some(Souris::default()));
    }
}
