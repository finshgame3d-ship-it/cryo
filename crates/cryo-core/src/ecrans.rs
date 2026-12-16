//! Tous les écrans gérés par Cryo, quelle que soit leur famille.
//!
//! Chaque famille (Thermalright HID, bulk, LY, SCSI ; NZXT ; écrans USB-C…)
//! implémente [`Ecran`]. Le service ne connaît que ce trait : il dessine un
//! canevas à la taille donnée par [`Ecran::canevas`], et l'écran se charge de
//! le tourner, de l'encoder (RGB565 ou JPEG) et de l'envoyer.

use crate::encodage::{rgb565, tourner_horaire};
use crate::erreur::{Erreur, Resultat};
use crate::image::Image;
use crate::profil::Profil;

/// Un écran ouvert, prêt à recevoir des images.
pub trait Ecran: Send {
    /// Nom lisible, ex. « Thermalright 320×240 (PM 51) ».
    fn nom(&self) -> String;
    /// Taille du canevas à dessiner pour cette orientation (0/90/180/270).
    fn canevas(&self, orientation: u32) -> (u32, u32);
    /// Envoie un canevas dessiné dans l'orientation donnée.
    fn envoyer(&mut self, canevas: &Image, orientation: u32) -> Resultat<()>;
}

/// Lien brut vers un écran (HID, USB bulk, SCSI, série…).
pub trait Lien: Send {
    /// Écrit tout `donnees` (le lien découpe selon ses contraintes).
    fn ecrire(&mut self, donnees: &[u8]) -> Resultat<()>;
    /// Lit jusqu'à `taille` octets ; vide si rien n'arrive dans le délai.
    fn lire(&mut self, taille: usize, delai_ms: u32) -> Resultat<Vec<u8>>;
}

/// Tourne puis encode un canevas selon le profil de l'écran.
pub fn charge_utile(p: &Profil, canevas: &Image, orientation: u32, zero_fin_ligne: bool) -> Resultat<Vec<u8>> {
    let attendu = p.canevas(orientation);
    let img = if (canevas.largeur, canevas.hauteur) != attendu {
        crate::encodage::ajuster_dans(canevas, attendu.0, attendu.1)
    } else {
        canevas.clone()
    };
    let fil = tourner_horaire(&img, p.angle_fil(orientation));
    if p.jpeg {
        jpeg(&fil, 90)
    } else {
        Ok(rgb565_brut(&fil, p.gros_boutiste, zero_fin_ligne))
    }
}

/// Pixels en RGB565 (petit ou gros boutiste).
pub fn rgb565_brut(img: &Image, gros_boutiste: bool, zero_fin_ligne: bool) -> Vec<u8> {
    crate::encodage::en_rgb565(img, gros_boutiste, zero_fin_ligne)
}

/// Image en JPEG (qualité 1-100).
pub fn jpeg(img: &Image, qualite: u8) -> Resultat<Vec<u8>> {
    let mut sortie = Vec::with_capacity((img.largeur * img.hauteur) as usize / 4);
    let enc = jpeg_encoder::Encoder::new(&mut sortie, qualite);
    enc.encode(&img.rgb, img.largeur as u16, img.hauteur as u16, jpeg_encoder::ColorType::Rgb)
        .map_err(|e| Erreur::Envoi(format!("JPEG : {e}")))?;
    Ok(sortie)
}

/// Pixel RGB565 d'une couleur (utile aux familles qui envoient des aplats).
pub fn couleur_565(c: [u8; 3]) -> u16 {
    rgb565(c)
}
