//! Pilotage des fraiseuses Isel à contrôleur IMC4 (Isel CPM 2018-TS) par le port série, sans Grbl.
//!
//! - [`protocol`] : trames `@0` et octets de contrôle, décodage des réponses ;
//! - [`axes`] : profil de la machine, impulsions par mm décimales, courses, broche ;
//! - [`nc`] : traduction d'un programme G-code de MakerCraft en trames `@0A` / `@0B` ;
//! - [`runner`] : envoi d'un programme, journal des trames, pause et arrêt propre ;
//! - [`port`] et [`emulator`] : port série réel et émulateur de la carte.

pub mod axes;
pub mod emulator;
pub mod nc;
pub mod port;
pub mod protocol;
pub mod runner;

pub use axes::{IselAxis, IselMachine, SpindleOutput};
pub use nc::{IselProgram, NcError, Placement, Step, translate};
pub use port::IselPort;
pub use runner::{Dir, IselError, IselRun, IselSession, LogLine, RunEvent, RunOptions, RunRequest};
