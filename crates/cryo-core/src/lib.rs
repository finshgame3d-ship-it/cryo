//! Cœur de **Cryo** : tout ce qui parle aux écrans Thermalright.
//!
//! - [`registre`] : les écrans connus (identifiants USB, protocole, statut) ;
//! - [`image`] : une image RGB simple, sans dépendance ;
//! - [`encodage`] : rotation, RGB565 et construction des trames ;
//! - [`transport`] : l'abstraction USB (vrai HID ou faux écran) ;
//! - [`hid_type2`] : le protocole des écrans HID « type 2 » (0416:5302) ;
//! - [`conflits`] : les programmes qui écrivent aussi sur l'écran.
//!
//! Le protocole est repris du prototype Python *Vitrail*, validé sur un vrai
//! écran (Frozen Warframe, PM=51) ; les tests vérifient que les trames Rust
//! sont identiques, octet pour octet, à celles du prototype.

pub mod conflits;
pub mod ecrans;
pub mod profil;
pub mod thermalright;
pub mod lianli;
pub mod turing;
pub mod corsair;
pub mod corsair_rgb;
pub mod via;
pub mod encodage;
pub mod erreur;
pub mod hid_type2;
pub mod image;
#[cfg(feature = "materiel")]
pub mod materiel;
#[cfg(all(feature = "materiel", windows))]
pub mod scsi;
pub mod registre;
pub mod transport;

#[cfg(any(test, feature = "faux"))]
pub mod faux;

pub use encodage::{Orientation, OptionsEncodage};
pub use erreur::{Erreur, Resultat};
pub use hid_type2::{InfosPanneau, PanneauHidType2};
pub use image::Image;
