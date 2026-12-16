//! Petits écrans USB-C « Turing Smart Screen » / « UsbMonitor » (3,5", 5",
//! 7") et XuanFang, vus comme un port série (1A86:5722).
//!
//! Protocoles repris de turing-smart-screen-python (GPL-3, © Matthieu
//! Houdebine et contributeurs), réécrits pour Cryo. À l'essai.

use crate::ecrans::{Ecran, Lien};
use crate::encodage::{ajuster_dans, tourner_horaire};
use crate::erreur::Resultat;
use crate::image::Image;

/// Révision du protocole.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Revision {
    /// Turing 3,5" et UsbMonitor 3,5" / 5" / 7".
    A,
    /// XuanFang 3,5".
    B,
}

/// Commande de la révision A : coordonnées tassées sur 5 octets + commande.
pub fn commande_a(cmd: u8, x: u16, y: u16, ex: u16, ey: u16) -> [u8; 6] {
    [
        (x >> 2) as u8,
        (((x & 3) << 6) + (y >> 4)) as u8,
        (((y & 15) << 4) + (ex >> 6)) as u8,
        (((ex & 63) << 2) + (ey >> 8)) as u8,
        (ey & 255) as u8,
        cmd,
    ]
}

/// Commande de la révision B : commande, 8 octets, commande.
pub fn commande_b(cmd: u8, p: &[u8]) -> [u8; 10] {
    let mut b = [0u8; 10];
    b[0] = cmd;
    b[9] = cmd;
    let n = p.len().min(8);
    b[1..1 + n].copy_from_slice(&p[..n]);
    b
}

const A_BONJOUR: u8 = 69;
const A_LUMINOSITE: u8 = 110;
const A_IMAGE: u8 = 197;
const B_BONJOUR: u8 = 0xCA;
const B_ORIENTATION: u8 = 0xCB;
const B_IMAGE: u8 = 0xCC;
const B_LUMINOSITE: u8 = 0xCE;

pub struct Turing<L: Lien> {
    lien: L,
    rev: Revision,
    /// Définition native, en portrait (largeur < hauteur).
    largeur: u32,
    hauteur: u32,
}

impl<L: Lien> Turing<L> {
    pub fn connecter(mut lien: L, rev: Revision) -> Resultat<Self> {
        let (mut l, mut h) = (320, 480);
        match rev {
            Revision::A => {
                lien.ecrire(&[A_BONJOUR; 6])?;
                let r = lien.lire(6, 500)?;
                // UsbMonitor : 6 fois 1, 2 ou 3 selon la taille
                match r.first().copied() {
                    Some(2) if r.iter().all(|&b| b == 2) => (l, h) = (480, 800),
                    Some(3) if r.iter().all(|&b| b == 3) => (l, h) = (600, 1024),
                    _ => {}
                }
                // Luminosité : 0 = la plus forte
                lien.ecrire(&commande_a(A_LUMINOSITE, 0, 0, 0, 0))?;
            }
            Revision::B => {
                lien.ecrire(&commande_b(B_BONJOUR, b"HELLO"))?;
                let _ = lien.lire(10, 500)?;
                lien.ecrire(&commande_b(B_ORIENTATION, &[0]))?; // portrait
                lien.ecrire(&commande_b(B_LUMINOSITE, &[255]))?;
            }
        }
        Ok(Self { lien, rev, largeur: l, hauteur: h })
    }
}

impl<L: Lien> Ecran for Turing<L> {
    fn nom(&self) -> String {
        let r = if self.rev == Revision::A { "Turing / UsbMonitor" } else { "XuanFang" };
        format!("{r} {}×{}", self.hauteur, self.largeur)
    }

    /// L'écran est en portrait ; on dessine en paysage par défaut.
    fn canevas(&self, o: u32) -> (u32, u32) {
        if o % 180 == 90 { (self.largeur, self.hauteur) } else { (self.hauteur, self.largeur) }
    }

    fn envoyer(&mut self, canevas: &Image, o: u32) -> Resultat<()> {
        let attendu = self.canevas(o);
        let img = if (canevas.largeur, canevas.hauteur) != attendu { ajuster_dans(canevas, attendu.0, attendu.1) } else { canevas.clone() };
        // Paysage : quart de tour pour revenir au portrait de la dalle
        let angle = match o % 360 {
            90 => 0,
            180 => 270,
            270 => 180,
            _ => 90,
        };
        let img = tourner_horaire(&img, angle);
        let (l, h) = (self.largeur as u16, self.hauteur as u16);
        let gros = self.rev == Revision::B;
        let mut px = Vec::with_capacity(img.rgb.len() / 3 * 2);
        for c in img.rgb.chunks_exact(3) {
            let v = crate::ecrans::couleur_565([c[0], c[1], c[2]]);
            px.extend_from_slice(&if gros { v.to_be_bytes() } else { v.to_le_bytes() });
        }
        match self.rev {
            Revision::A => self.lien.ecrire(&commande_a(A_IMAGE, 0, 0, l - 1, h - 1))?,
            Revision::B => {
                let (x1, y1) = (l - 1, h - 1);
                self.lien.ecrire(&commande_b(B_IMAGE, &[0, 0, 0, 0, (x1 >> 8) as u8, x1 as u8, (y1 >> 8) as u8, y1 as u8]))?
            }
        }
        // Par paquets de 8 lignes, comme le projet d'origine
        for bloc in px.chunks(l as usize * 8) {
            self.lien.ecrire(bloc)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Faux(Vec<Vec<u8>>, Vec<u8>);
    impl Lien for Faux {
        fn ecrire(&mut self, d: &[u8]) -> Resultat<()> {
            self.0.push(d.to_vec());
            Ok(())
        }
        fn lire(&mut self, _t: usize, _d: u32) -> Resultat<Vec<u8>> {
            Ok(self.1.clone())
        }
    }

    #[test]
    fn commandes() {
        // Valeurs calculées avec le projet d'origine
        assert_eq!(commande_a(197, 0, 0, 319, 479), [0, 0, 0x04, 0xFD, 0xDF, 197]);
        assert_eq!(commande_b(0xCC, &[1, 2]), [0xCC, 1, 2, 0, 0, 0, 0, 0, 0, 0xCC]);
    }

    #[test]
    fn tailles_et_envoi() {
        let t = Turing::connecter(Faux(Vec::new(), vec![2; 6]), Revision::A).unwrap();
        assert_eq!((t.largeur, t.hauteur), (480, 800));
        let mut t = Turing::connecter(Faux(Vec::new(), Vec::new()), Revision::A).unwrap();
        assert_eq!(t.canevas(0), (480, 320));
        t.envoyer(&Image::unie(320, 240, [255, 0, 0]), 0).unwrap();
        let octets: usize = t.lien.0.iter().skip(3).map(|b| b.len()).sum();
        assert_eq!(octets, 320 * 480 * 2);
        let mut b = Turing::connecter(Faux(Vec::new(), Vec::new()), Revision::B).unwrap();
        b.envoyer(&Image::unie(240, 320, [0, 0, 255]), 90).unwrap();
    }
}
