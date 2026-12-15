//! Abstraction du lien USB, pour pouvoir brancher un faux écran dans les tests.

use crate::encodage::TAILLE_RAPPORT;
use crate::erreur::Resultat;

/// Un lien capable d'envoyer et recevoir des rapports de 512 octets.
pub trait Transport {
    fn ecrire(&mut self, rapport: &[u8; TAILLE_RAPPORT]) -> Resultat<()>;
    /// Lit un rapport (jusqu'à 1024 octets) ; vide si rien n'arrive à temps.
    fn lire(&mut self, delai_ms: i32) -> Resultat<Vec<u8>>;
}

/// Description d'une interface HID trouvée sur le système.
#[derive(Clone, Debug)]
pub struct InterfaceHid {
    pub chemin: String,
    pub vid: u16,
    pub pid: u16,
    pub interface: i32,
    pub page_usage: u16,
    pub usage: u16,
    pub produit: String,
}

/// L'écran est composite : l'interface 0 porte les données, l'interface 1 est
/// un faux clavier. On préfère l'interface 0 avec une page d'usage fabricant.
pub fn choisir_interface(interfaces: &[InterfaceHid]) -> Option<&InterfaceHid> {
    interfaces.iter().max_by_key(|i| (i.interface == 0, i.page_usage >= 0xFF00))
}

#[cfg(feature = "materiel")]
pub mod hid {
    //! Transport réel via hidapi (Windows : pilote HID natif, pas de Zadig).
    use super::*;
    use crate::erreur::Erreur;
    use hidapi::{HidApi, HidDevice};
    use std::ffi::CString;

    pub fn lister(vid: u16, pid: u16) -> Resultat<Vec<InterfaceHid>> {
        let api = HidApi::new().map_err(|e| Erreur::Ouverture(e.to_string()))?;
        Ok(api
            .device_list()
            .filter(|d| d.vendor_id() == vid && d.product_id() == pid)
            .map(|d| InterfaceHid {
                chemin: d.path().to_string_lossy().into_owned(),
                vid: d.vendor_id(),
                pid: d.product_id(),
                interface: d.interface_number(),
                page_usage: d.usage_page(),
                usage: d.usage(),
                produit: d.product_string().unwrap_or("").to_string(),
            })
            .collect())
    }

    pub struct TransportHid {
        dev: HidDevice,
        // L'API doit vivre aussi longtemps que le périphérique.
        _api: HidApi,
    }

    impl TransportHid {
        pub fn ouvrir(chemin: &str) -> Resultat<Self> {
            let api = HidApi::new().map_err(|e| Erreur::Ouverture(e.to_string()))?;
            let c = CString::new(chemin).map_err(|e| Erreur::Ouverture(e.to_string()))?;
            let dev = api.open_path(&c).map_err(|e| Erreur::Ouverture(e.to_string()))?;
            dev.set_blocking_mode(true).map_err(|e| Erreur::Ouverture(e.to_string()))?;
            Ok(Self { dev, _api: api })
        }
    }

    impl Transport for TransportHid {
        fn ecrire(&mut self, rapport: &[u8; TAILLE_RAPPORT]) -> Resultat<()> {
            // Octet 0 = ID de rapport (0) ; Windows transfère alors 513 octets.
            let mut buf = [0u8; TAILLE_RAPPORT + 1];
            buf[1..].copy_from_slice(rapport);
            let n = self.dev.write(&buf).map_err(|e| Erreur::Envoi(e.to_string()))?;
            if n < TAILLE_RAPPORT {
                return Err(Erreur::Envoi(format!("écriture incomplète ({n}/{})", buf.len())));
            }
            Ok(())
        }

        fn lire(&mut self, delai_ms: i32) -> Resultat<Vec<u8>> {
            let mut buf = vec![0u8; 1024];
            let n = self.dev.read_timeout(&mut buf, delai_ms).map_err(|e| Erreur::Envoi(e.to_string()))?;
            buf.truncate(n);
            Ok(buf)
        }
    }
}
