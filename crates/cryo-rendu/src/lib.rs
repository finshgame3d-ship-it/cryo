//! Moteur de rendu de **Cryo** : transforme un thème (fond + calques) et les
//! valeurs des capteurs en une image prête pour l'écran.
//!
//! - [`theme`] : le format des thèmes (JSON), lisible et modifiable à la main ;
//! - [`moteur`] : le rendu image par image (tiny-skia, anticrénelé) ;
//! - [`animation`] : fonds animés pré-calculés (GIF, vidéo via ffmpeg) ;
//! - [`capteurs`] : les valeurs affichées par les widgets ;
//! - [`horloge`] : formats d'heure et de date en français.
//!
//! Principe d'économie : tout ce qui coûte cher (décodage d'image, de GIF,
//! de vidéo, mise à l'échelle) est fait une fois au chargement. Chaque image
//! ne fait que composer des calques déjà prêts.

pub mod animation;
pub mod capteurs;
pub mod couleur;
mod dessin;
pub mod erreur;
pub mod externes;
pub mod horloge;
pub mod moteur;
pub mod palette;
pub mod texte;
pub mod theme;

pub use capteurs::{Capteurs, ValeursCapteurs};
pub use couleur::Couleur;
pub use erreur::{Erreur, Resultat};
pub use moteur::Moteur;
pub use theme::Theme;
