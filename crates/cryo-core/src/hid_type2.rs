//! Protocole des écrans HID « type 2 » (USB 0416:5302).
//!
//! 1. Poignée de main : rapport `DA DB DC DD | 8x00 | 01 00 00 00 | zéros`.
//!    La réponse commence aussi par la signature ; octet 5 = PM (modèle),
//!    octet 4 = SUB (variante). PM 51 = Frozen Warframe (320x240).
//! 2. Images : voir [`crate::encodage`].
//! 3. L'écran revient à son logo si on arrête d'envoyer : il faut un flux
//!    continu (au moins une image toutes les ~2 s).

use std::thread::sleep;
use std::time::Duration;

use crate::encodage::{self, OptionsEncodage, MAGIC, TAILLE_RAPPORT};
use crate::erreur::{Erreur, Resultat};
use crate::image::Image;
use crate::transport::Transport;

pub const VID: u16 = 0x0416;
pub const PID: u16 = 0x5302;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InfosPanneau {
    pub pm: u8,
    pub sub: u8,
    /// Réponse brute à la poignée de main (diagnostic).
    pub reponse: Vec<u8>,
}

impl InfosPanneau {
    pub fn nom_modele(&self) -> &'static str {
        match self.pm {
            51 => "Frozen Warframe (320x240)",
            58 => "320x240",
            _ => "inconnu (traité comme 320x240)",
        }
    }
}

pub struct PanneauHidType2<T: Transport> {
    transport: T,
    pub options: OptionsEncodage,
    /// Pause entre deux rapports (diagnostic, 0 par défaut).
    pub pause_rapport: Duration,
    pub infos: Option<InfosPanneau>,
}

impl<T: Transport> PanneauHidType2<T> {
    pub fn nouveau(transport: T, options: OptionsEncodage) -> Self {
        Self { transport, options, pause_rapport: Duration::ZERO, infos: None }
    }

    /// Identification du panneau ; à faire avant le premier envoi d'image.
    pub fn poignee_de_main(&mut self) -> Resultat<&InfosPanneau> {
        let paquet = encodage::paquet_poignee_de_main();
        let mut derniere = Vec::new();
        for _ in 0..3 {
            sleep(Duration::from_millis(50));
            self.transport.ecrire(&paquet)?;
            sleep(Duration::from_millis(200));
            let mut rep = self.transport.lire(5000)?;
            // Selon le pilote, l'ID de rapport 0 peut rester en tête.
            if rep.len() > 5 && rep[0] == 0 && rep[1..5] == MAGIC {
                rep.remove(0);
            }
            if rep.len() >= 6 && rep[..4] == MAGIC {
                let infos = InfosPanneau { pm: rep[5], sub: rep[4], reponse: rep };
                log::info!("poignée de main OK : PM={} SUB={}", infos.pm, infos.sub);
                return Ok(self.infos.insert(infos));
            }
            log::warn!("réponse inattendue ({} octets)", rep.len());
            derniere = rep;
            sleep(Duration::from_millis(500));
        }
        Err(Erreur::PoigneeDeMain(format!(
            "réponse invalide : {}",
            derniere.iter().take(16).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" ")
        )))
    }

    pub fn envoyer_trame(&mut self, trame: &[u8]) -> Resultat<()> {
        debug_assert_eq!(trame.len() % TAILLE_RAPPORT, 0);
        for bloc in trame.chunks_exact(TAILLE_RAPPORT) {
            self.transport.ecrire(bloc.try_into().expect("bloc de 512 octets"))?;
            if !self.pause_rapport.is_zero() {
                sleep(self.pause_rapport);
            }
        }
        Ok(())
    }

    /// Encode et envoie un canevas à la taille de l'orientation choisie.
    pub fn afficher(&mut self, img: &Image) -> Resultat<()> {
        let trame = encodage::encoder_image(img, self.options)?;
        self.envoyer_trame(&trame)
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }
}

#[cfg(feature = "materiel")]
pub mod materiel {
    //! Ouverture du vrai écran, avec plusieurs essais : certains firmwares
    //! redémarrent sur la poignée de main et disparaissent un instant.
    use super::*;
    use crate::transport::hid::{lister, TransportHid};
    use crate::transport::{choisir_interface, InterfaceHid};

    pub fn interfaces() -> Resultat<Vec<InterfaceHid>> {
        lister(VID, PID)
    }

    pub fn ouvrir(options: OptionsEncodage, poignee: bool, essais: u32)
        -> Resultat<PanneauHidType2<TransportHid>>
    {
        let mut derniere = Erreur::EcranIntrouvable;
        for essai in 1..=essais.max(1) {
            let res = (|| {
                let liste = interfaces()?;
                let itf = choisir_interface(&liste).ok_or(Erreur::EcranIntrouvable)?;
                log::info!("interface ouverte : {} (page d'usage 0x{:04X})", itf.chemin, itf.page_usage);
                let mut p = PanneauHidType2::nouveau(TransportHid::ouvrir(&itf.chemin)?, options);
                if poignee {
                    p.poignee_de_main()?;
                }
                Ok(p)
            })();
            match res {
                Ok(p) => return Ok(p),
                Err(e) => {
                    log::warn!("ouverture {essai}/{essais} ratée : {e}");
                    derniere = e;
                    sleep(Duration::from_secs(1));
                }
            }
        }
        Err(derniere)
    }
}
