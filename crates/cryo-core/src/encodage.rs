//! Rotation, conversion RGB565 et construction des trames du protocole
//! HID « type 2 ».
//!
//! Le panneau 320x240 est câblé en portrait : on lui envoie une image
//! 240x320 obtenue en tournant le canevas dans le sens horaire. Les pixels
//! sont en RGB565 petit-boutiste, précédés d'un en-tête de 20 octets, et la
//! trame est complétée par des zéros jusqu'à un multiple de 512 octets.

use crate::erreur::{Erreur, Resultat};
use crate::image::Image;

pub const MAGIC: [u8; 4] = [0xDA, 0xDB, 0xDC, 0xDD];
pub const TAILLE_RAPPORT: usize = 512;
/// Taille « paysage » vue par l'utilisateur.
pub const LARGEUR: u32 = 320;
pub const HAUTEUR: u32 = 240;
pub const TAILLE_PIXELS: usize = (LARGEUR * HAUTEUR * 2) as usize; // 153 600
pub const TAILLE_ENTETE: usize = 20;

/// Sens dans lequel l'écran est monté (rotation du contenu, sens anti-horaire).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Orientation {
    #[default]
    Paysage,          // 0°
    Portrait,         // 90°
    PaysageInverse,   // 180°
    PortraitInverse,  // 270°
}

impl Orientation {
    pub fn degres(self) -> u32 {
        match self {
            Self::Paysage => 0,
            Self::Portrait => 90,
            Self::PaysageInverse => 180,
            Self::PortraitInverse => 270,
        }
    }

    pub fn depuis_degres(d: u32) -> Option<Self> {
        match d % 360 {
            0 => Some(Self::Paysage),
            90 => Some(Self::Portrait),
            180 => Some(Self::PaysageInverse),
            270 => Some(Self::PortraitInverse),
            _ => None,
        }
    }

    /// Taille du canevas sur lequel on dessine pour cette orientation.
    pub fn taille_canevas(self) -> (u32, u32) {
        if self.degres() % 180 == 0 { (LARGEUR, HAUTEUR) } else { (HAUTEUR, LARGEUR) }
    }

    /// Rotation horaire à appliquer avant l'envoi.
    /// TRCC : orientation 0/90/180/270 -> 90/0/270/180 pour les 320x240.
    pub fn angle_fil(self) -> u32 {
        (360 + 90 - self.degres()) % 360
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptionsEncodage {
    pub orientation: Orientation,
    /// Octet de poids fort en premier (aucun écran connu ne l'utilise en 320x240).
    pub gros_boutiste: bool,
    /// Pixel 0000 en fin de chaque ligne du fil, comme dans les captures de TRCC.
    pub zero_fin_ligne: bool,
}

/// Tourne l'image de `angle` degrés dans le sens horaire (0, 90, 180, 270).
pub fn tourner_horaire(src: &Image, angle: u32) -> Image {
    let (w, h) = (src.largeur, src.hauteur);
    match angle % 360 {
        0 => src.clone(),
        90 => Image::depuis_fn(h, w, |x, y| src.pixel(y, h - 1 - x)),
        180 => Image::depuis_fn(w, h, |x, y| src.pixel(w - 1 - x, h - 1 - y)),
        270 => Image::depuis_fn(h, w, |x, y| src.pixel(w - 1 - y, x)),
        _ => panic!("angle non multiple de 90 : {angle}"),
    }
}

/// Met l'image dans un cadre `l`×`h` sans la déformer (bandes noires),
/// par ex. un thème paysage sur un écran tourné à 90°.
pub fn ajuster_dans(src: &Image, l: u32, h: u32) -> Image {
    if (src.largeur, src.hauteur) == (l, h) {
        return src.clone();
    }
    let e = (l as f32 / src.largeur as f32).min(h as f32 / src.hauteur as f32);
    let (nl, nh) = ((src.largeur as f32 * e).round() as u32, (src.hauteur as f32 * e).round() as u32);
    let (ox, oy) = ((l - nl.min(l)) / 2, (h - nh.min(h)) / 2);
    Image::depuis_fn(l, h, |x, y| {
        if x < ox || y < oy || x >= ox + nl || y >= oy + nh {
            return [0, 0, 0];
        }
        // Bilinéaire
        let fx = ((x - ox) as f32 + 0.5) / e - 0.5;
        let fy = ((y - oy) as f32 + 0.5) / e - 0.5;
        let (x0, y0) = (fx.floor().max(0.0) as u32, fy.floor().max(0.0) as u32);
        let (x1, y1) = ((x0 + 1).min(src.largeur - 1), (y0 + 1).min(src.hauteur - 1));
        let (tx, ty) = ((fx - x0 as f32).clamp(0.0, 1.0), (fy - y0 as f32).clamp(0.0, 1.0));
        let (a, b, c, d) = (src.pixel(x0, y0), src.pixel(x1, y0), src.pixel(x0, y1), src.pixel(x1, y1));
        let mut p = [0u8; 3];
        for i in 0..3 {
            let haut = a[i] as f32 * (1.0 - tx) + b[i] as f32 * tx;
            let bas = c[i] as f32 * (1.0 - tx) + d[i] as f32 * tx;
            p[i] = (haut * (1.0 - ty) + bas * ty).round() as u8;
        }
        p
    })
}

#[inline]
pub fn rgb565([r, g, b]: [u8; 3]) -> u16 {
    ((r as u16 >> 3) << 11) | ((g as u16 >> 2) << 5) | (b as u16 >> 3)
}

/// Pixels de l'image (déjà tournée, 240 de large) en RGB565.
pub fn en_rgb565(img: &Image, gros_boutiste: bool, zero_fin_ligne: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity((img.largeur * img.hauteur * 2) as usize);
    for y in 0..img.hauteur {
        for x in 0..img.largeur {
            let v = if zero_fin_ligne && x == img.largeur - 1 { 0 } else { rgb565(img.pixel(x, y)) };
            out.extend_from_slice(&if gros_boutiste { v.to_be_bytes() } else { v.to_le_bytes() });
        }
    }
    out
}

/// En-tête de 20 octets + pixels + remplissage jusqu'à un multiple de 512.
pub fn construire_trame(pixels: &[u8]) -> Vec<u8> {
    let mut trame = Vec::with_capacity(TAILLE_ENTETE + pixels.len() + TAILLE_RAPPORT);
    trame.extend_from_slice(&MAGIC);
    trame.extend_from_slice(&[0x02, 0x00]); // commande : image
    trame.extend_from_slice(&[0x01, 0x00]); // format : RGB565
    trame.extend_from_slice(&240u16.to_le_bytes()); // géométrie du fil, fixe dans TRCC
    trame.extend_from_slice(&320u16.to_le_bytes());
    trame.extend_from_slice(&[0x02, 0x00, 0x00, 0x00]);
    trame.extend_from_slice(&(pixels.len() as u32).to_le_bytes());
    trame.extend_from_slice(pixels);
    let reste = (TAILLE_RAPPORT - trame.len() % TAILLE_RAPPORT) % TAILLE_RAPPORT;
    trame.resize(trame.len() + reste, 0);
    trame
}

/// Canevas (à la taille de l'orientation) -> trame complète prête à envoyer.
pub fn encoder_image(img: &Image, opts: OptionsEncodage) -> Resultat<Vec<u8>> {
    let (l, h) = opts.orientation.taille_canevas();
    if (img.largeur, img.hauteur) != (l, h) {
        return Err(Erreur::TailleImage {
            attendu_l: l, attendu_h: h, recu_l: img.largeur, recu_h: img.hauteur,
        });
    }
    let fil = tourner_horaire(img, opts.orientation.angle_fil());
    Ok(construire_trame(&en_rgb565(&fil, opts.gros_boutiste, opts.zero_fin_ligne)))
}

/// Paquet de poignée de main (512 octets).
pub fn paquet_poignee_de_main() -> [u8; TAILLE_RAPPORT] {
    let mut p = [0u8; TAILLE_RAPPORT];
    p[..4].copy_from_slice(&MAGIC);
    p[12] = 0x01;
    p
}
