//! **Cryo**, le service : garde l'écran allumé avec le thème choisi.
//!
//! - [`config`] : réglages et dossiers (%APPDATA%\Cryo) ;
//! - [`service`] : la boucle d'affichage (conflits, reconnexion, pause…),
//!   indépendante du matériel pour être testée avec le faux écran ;
//! - [`demarrage`] : lancement à l'ouverture de session avec les droits
//!   administrateur (Planificateur de tâches), sans fenêtre UAC à chaque fois ;
//! - [`instance`] : une seule instance, qui se réveille si on relance Cryo ;
//! - [`journal`] : fichier journal.

pub mod config;
pub mod demarrage;
pub mod dons;
pub mod langue;
pub mod rgb;
pub mod ventilos;
pub mod clavier;
pub mod musique;
#[cfg(feature = "interface")]
pub mod discord;
pub mod instance;
pub mod journal;
pub mod service;
