//! Faux écran 0416:5302 : se comporte comme le vrai d'après le protocole.
//!
//! - refuse tout rapport mal formé (consigné dans `erreurs`) ;
//! - répond à la poignée de main (PM=51, SUB=0 comme le Frozen Warframe) ;
//! - reconstitue chaque image reçue telle que le panneau l'afficherait ;
//! - peut simuler un débranchement après N rapports.

use std::sync::{Arc, Mutex};

use crate::encodage::{MAGIC, TAILLE_ENTETE, TAILLE_PIXELS, TAILLE_RAPPORT};
use crate::erreur::{Erreur, Resultat};
use crate::image::Image;
use crate::transport::Transport;

#[derive(Debug)]
pub struct EtatFaux {
    pub pm: u8,
    pub sub: u8,
    pub poignees: u32,
    pub images: Vec<Image>,
    pub erreurs: Vec<String>,
    pub rapports: u64,
    pub branche: bool,
    /// Nombre de rapports avant un débranchement simulé.
    pub panne_dans: Option<u32>,
}

impl Default for EtatFaux {
    fn default() -> Self {
        Self { pm: 51, sub: 0, poignees: 0, images: vec![], erreurs: vec![], rapports: 0,
               branche: true, panne_dans: None }
    }
}

pub type Partage = Arc<Mutex<EtatFaux>>;

pub struct FauxEcran {
    pub etat: Partage,
    reponse: Vec<u8>,
    tampon: Vec<u8>,
    attendu: Option<usize>,
}

impl FauxEcran {
    pub fn nouveau() -> (Self, Partage) {
        let etat: Partage = Arc::default();
        (Self::avec_etat(etat.clone()), etat)
    }

    /// Nouvelle connexion au même faux écran (l'état survit aux reconnexions).
    pub fn avec_etat(etat: Partage) -> Self {
        Self { etat, reponse: vec![], tampon: vec![], attendu: None }
    }
}

/// RGB565 petit-boutiste 240x320 -> image 320x240 vue sur le panneau
/// (on défait la rotation horaire de 90°).
pub fn decoder_fil(pixels: &[u8]) -> Image {
    let px = |x: u32, y: u32| {
        let i = ((y * 240 + x) * 2) as usize;
        let v = u16::from_le_bytes([pixels[i], pixels[i + 1]]) as u32;
        [
            (((v >> 11) & 0x1F) * 255 / 31) as u8,
            (((v >> 5) & 0x3F) * 255 / 63) as u8,
            ((v & 0x1F) * 255 / 31) as u8,
        ]
    };
    // fil(x', y') = vue(y', 239 - x')  =>  vue(x, y) = fil(239 - y, x)
    Image::depuis_fn(320, 240, |x, y| px(239 - y, x))
}

impl Transport for FauxEcran {
    fn ecrire(&mut self, bloc: &[u8; TAILLE_RAPPORT]) -> Resultat<()> {
        let mut e = self.etat.lock().unwrap();
        if !e.branche {
            return Err(Erreur::Envoi("périphérique débranché".into()));
        }
        if let Some(n) = e.panne_dans.as_mut() {
            *n = n.saturating_sub(1);
            if *n == 0 {
                e.panne_dans = None;
                e.branche = false;
                return Err(Erreur::Envoi("périphérique débranché".into()));
            }
        }
        e.rapports += 1;
        if self.attendu.is_none() {
            if bloc[..4] != MAGIC {
                e.erreurs.push(format!("bloc sans en-tête : {:02x?}", &bloc[..8]));
                return Ok(());
            }
            if bloc[4] == 0 && bloc[12] == 1 {
                e.poignees += 1;
                let mut rep = vec![0u8; 512];
                rep[..4].copy_from_slice(&MAGIC);
                rep[4] = e.sub;
                rep[5] = e.pm;
                rep[12] = 1;
                self.reponse = rep;
                return Ok(());
            }
            if bloc[4..6] != [2, 0] {
                e.erreurs.push(format!("commande inconnue : {:02x?}", &bloc[4..6]));
                return Ok(());
            }
            if bloc[6..8] != [1, 0] || bloc[8..12] != [0xF0, 0, 0x40, 1] {
                e.erreurs.push(format!("en-tête image inattendu : {:02x?}", &bloc[..20]));
            }
            let taille = u32::from_le_bytes(bloc[16..20].try_into().unwrap()) as usize;
            if taille != TAILLE_PIXELS {
                e.erreurs.push(format!("taille annoncée {taille} au lieu de {TAILLE_PIXELS}"));
            }
            let total = TAILLE_ENTETE + taille;
            self.attendu = Some(total + (TAILLE_RAPPORT - total % TAILLE_RAPPORT) % TAILLE_RAPPORT);
            self.tampon.clear();
        }
        self.tampon.extend_from_slice(bloc);
        if self.tampon.len() >= self.attendu.unwrap() {
            if self.tampon[TAILLE_ENTETE + TAILLE_PIXELS..].iter().any(|&b| b != 0) {
                e.erreurs.push("remplissage non nul".into());
            }
            let img = decoder_fil(&self.tampon[TAILLE_ENTETE..TAILLE_ENTETE + TAILLE_PIXELS]);
            e.images.push(img);
            self.attendu = None;
        }
        Ok(())
    }

    fn lire(&mut self, _delai_ms: i32) -> Resultat<Vec<u8>> {
        Ok(std::mem::take(&mut self.reponse))
    }
}
