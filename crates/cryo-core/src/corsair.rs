//! Écrans LCD Corsair : capuchon Elite LCD (Commander Core / H100i-H170i
//! Elite LCD), bloc XC7 Elite LCD, capuchon Nautilus LCD. 480×480, JPEG
//! envoyé par rapports HID de 1024 octets.
//!
//! Protocole repris d'OpenLinkHub (GPL-3, © jurkovic-nikola et
//! contributeurs), réécrit pour Cryo. À l'essai.

use crate::ecrans::{jpeg, Ecran, Lien};
use crate::encodage::{ajuster_dans, tourner_horaire};
use crate::erreur::Resultat;
use crate::image::Image;

const TAILLE: usize = 1024;
const ENTETE: usize = 8;

/// Paquets d'une image : [02, 05, 00, dernier, n°, 00, longueur (LE), JPEG…].
pub fn paquets(j: &[u8]) -> Vec<Vec<u8>> {
    let morceaux: Vec<&[u8]> = j.chunks(TAILLE - ENTETE).collect();
    let n = morceaux.len();
    morceaux.iter().enumerate().map(|(i, m)| {
        let mut p = vec![0u8; TAILLE];
        p[0] = 0x02;
        p[1] = 0x05;
        // L'écran affiche l'image au dernier paquet
        p[3] = u8::from(i + 1 == n);
        p[4] = i as u8;
        p[6..8].copy_from_slice(&(m.len() as u16).to_le_bytes());
        p[ENTETE..ENTETE + m.len()].copy_from_slice(m);
        p
    }).collect()
}

pub struct CorsairLcd<L: Lien> {
    lien: L,
    nom: &'static str,
}

impl<L: Lien> CorsairLcd<L> {
    pub fn connecter(lien: L, nom: &'static str) -> Resultat<Self> {
        Ok(Self { lien, nom })
    }
}

impl<L: Lien> Ecran for CorsairLcd<L> {
    fn nom(&self) -> String {
        format!("Corsair {} 480×480", self.nom)
    }
    fn canevas(&self, _o: u32) -> (u32, u32) {
        (480, 480)
    }
    fn envoyer(&mut self, canevas: &Image, o: u32) -> Resultat<()> {
        let img = if (canevas.largeur, canevas.hauteur) != (480, 480) { ajuster_dans(canevas, 480, 480) } else { canevas.clone() };
        let mut q = 90;
        let mut j = jpeg(&tourner_horaire(&img, o % 360), q)?;
        // 255 paquets au plus (numéro sur un octet)
        while j.len() > 255 * (TAILLE - ENTETE) && q > 40 {
            q -= 15;
            j = jpeg(&tourner_horaire(&img, o % 360), q)?;
        }
        for p in paquets(&j) {
            self.lien.ecrire(&p)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decoupage() {
        let j = vec![7u8; 2100];
        let p = paquets(&j);
        assert_eq!(p.len(), 3);
        assert_eq!(&p[0][..8], &[2, 5, 0, 0, 0, 0, 0xF8, 0x03]);
        assert_eq!(&p[2][..8], &[2, 5, 0, 1, 2, 0, 68, 0]);
    }
}
