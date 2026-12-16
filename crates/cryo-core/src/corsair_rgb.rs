//! Claviers Corsair pilotés directement par Cryo, quand le moteur RGB
//! (OpenRGB) ne les connaît pas : K65 RGB MINI, toutes révisions (1BAF,
//! 1BC3, 1BCF, 1BBD…).
//!
//! Protocole et disposition des touches repris d'OpenLinkHub (GPL-3, ©
//! jurkovic-nikola et contributeurs), réécrits pour Cryo. À l'essai.

/// Identifiants USB connus du K65 RGB MINI.
pub const PID_K65_MINI: &[u16] = &[0x1BAF, 0x1BC3, 0x1BCF, 0x1BBD];

/// Taille de la trame de couleurs (RGB par LED, aux décalages de TOUCHES).
pub const TRAME: usize = 371;

const TAILLE: usize = 1024;

/// Paquet : [rapport 0, 0x08, commande…, données…], 1025 octets.
pub fn paquet(cmd: &[u8], donnees: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; TAILLE + 1];
    p[1] = 0x08;
    p[2..2 + cmd.len()].copy_from_slice(cmd);
    let n = donnees.len().min(TAILLE - 1 - cmd.len());
    p[2 + cmd.len()..2 + cmd.len() + n].copy_from_slice(&donnees[..n]);
    p
}

pub const MODE_LOGICIEL: &[u8] = &[0x01, 0x03, 0x00, 0x02];
pub const MODE_MATERIEL: &[u8] = &[0x01, 0x03, 0x00, 0x01];
pub const ACTIVER_LED: &[u8] = &[0x0d, 0x01, 0x22];
pub const ECRIRE_COULEURS: &[u8] = &[0x06, 0x01];

/// Données de la commande « couleurs » : longueur (LE, 4 octets), type 12 00, trame.
pub fn couleurs(par_touche: &[[u8; 3]]) -> Vec<u8> {
    let mut trame = vec![0u8; TRAME];
    for ((_, _, _, decalages), c) in TOUCHES.iter().zip(par_touche) {
        for &d in decalages.iter() {
            let d = d as usize;
            if d + 2 < TRAME {
                trame[d..d + 3].copy_from_slice(c);
            }
        }
    }
    let mut v = Vec::with_capacity(TRAME + 6);
    v.extend_from_slice(&(TRAME as u16).to_le_bytes());
    v.extend_from_slice(&[0, 0, 0x12, 0x00]);
    v.extend_from_slice(&trame);
    v
}

#[cfg(feature = "materiel")]
pub use materiel::*;

#[cfg(feature = "materiel")]
mod materiel {
    use super::*;

    pub struct ClavierCorsair {
        dev: hidapi::HidDevice,
        _api: hidapi::HidApi,
        pub nom: String,
        pub chemin: String,
    }

    impl ClavierCorsair {
        fn commande(&self, cmd: &[u8], donnees: &[u8]) -> Result<(), String> {
            self.dev.write(&paquet(cmd, donnees)).map_err(|e| e.to_string())?;
            let mut r = [0u8; TAILLE];
            let _ = self.dev.read_timeout(&mut r, 100);
            Ok(())
        }

        /// Couleur de chaque touche, dans l'ordre de TOUCHES.
        pub fn envoyer(&mut self, par_touche: &[[u8; 3]]) -> Result<(), String> {
            self.commande(ECRIRE_COULEURS, &couleurs(par_touche))
        }
    }

    impl Drop for ClavierCorsair {
        /// Rend la main au clavier (ses propres effets) en quittant.
        fn drop(&mut self) {
            let _ = self.commande(MODE_MATERIEL, &[]);
        }
    }

    /// Claviers Corsair gérés par Cryo et branchés (interface 1).
    pub fn detecter() -> Vec<ClavierCorsair> {
        let Ok(api) = hidapi::HidApi::new() else { return Vec::new() };
        let mut v = Vec::new();
        for d in api.device_list() {
            if d.vendor_id() != 0x1B1C || !PID_K65_MINI.contains(&d.product_id()) || d.interface_number() != 1 {
                continue;
            }
            let chemin = d.path().to_string_lossy().into_owned();
            let Ok(api2) = hidapi::HidApi::new() else { continue };
            let Ok(dev) = api2.open_path(d.path()) else { continue };
            let k = ClavierCorsair { dev, _api: api2, nom: "Corsair K65 RGB MINI".into(), chemin };
            if k.commande(MODE_LOGICIEL, &[]).is_ok() && k.commande(ACTIVER_LED, &[]).is_ok() {
                log::info!("clavier {} piloté par Cryo ({:04X})", k.nom, d.product_id());
                v.push(k);
            }
        }
        v
    }
}

// (touche, centre x en 0..1, rangée, décalages dans la trame de couleurs)
pub const TOUCHES: &[(&str, f32, u8, &[u16])] = &[
    ("ESC", 0.0277, 0, &[123]),
    ("1", 0.0949, 0, &[90]),
    ("2", 0.1621, 0, &[93]),
    ("3", 0.2292, 0, &[96]),
    ("4", 0.2964, 0, &[99]),
    ("5", 0.3636, 0, &[102]),
    ("6", 0.4308, 0, &[105]),
    ("7", 0.4980, 0, &[108]),
    ("8", 0.5652, 0, &[111]),
    ("9", 0.6324, 0, &[114]),
    ("0", 0.6996, 0, &[117]),
    ("-", 0.7668, 0, &[135]),
    ("=", 0.8340, 0, &[138]),
    ("<---", 0.9289, 0, &[126]),
    ("TAB", 0.0395, 1, &[129]),
    ("Q", 0.1186, 1, &[60]),
    ("W", 0.1858, 1, &[78]),
    ("E", 0.2530, 1, &[24]),
    ("R", 0.3202, 1, &[63]),
    ("T", 0.3874, 1, &[69]),
    ("Y", 0.4545, 1, &[84]),
    ("U", 0.5217, 1, &[72]),
    ("I", 0.5889, 1, &[36]),
    ("O", 0.6561, 1, &[54]),
    ("P", 0.7233, 1, &[57]),
    ("[ {", 0.7905, 1, &[141]),
    ("] }", 0.8577, 1, &[144]),
    ("\\ |", 0.9407, 1, &[147]),
    ("CAPS", 0.0474, 2, &[171]),
    ("A", 0.1344, 2, &[12]),
    ("S", 0.2016, 2, &[66]),
    ("D", 0.2688, 2, &[21]),
    ("F", 0.3360, 2, &[27]),
    ("G", 0.4032, 2, &[30]),
    ("H", 0.4704, 2, &[33]),
    ("J", 0.5375, 2, &[39]),
    ("K", 0.6047, 2, &[42]),
    ("L", 0.6719, 2, &[45]),
    ("; :", 0.7391, 2, &[153]),
    ("' ''", 0.8063, 2, &[156]),
    ("ENTER", 0.9150, 2, &[120]),
    ("SHIFT", 0.0692, 3, &[318]),
    ("Z", 0.1779, 3, &[87]),
    ("X", 0.2451, 3, &[81]),
    ("C", 0.3123, 3, &[18]),
    ("V", 0.3794, 3, &[75]),
    ("B", 0.4466, 3, &[15]),
    ("N", 0.5138, 3, &[51]),
    ("M", 0.5810, 3, &[48]),
    (", <", 0.6482, 3, &[162]),
    (". >", 0.7154, 3, &[165]),
    ("/ ?", 0.7826, 3, &[168]),
    ("SHIFT", 0.8696, 3, &[330]),
    ("CTRL", 0.0356, 4, &[315]),
    ("WIN", 0.1186, 4, &[324]),
    ("ALT", 0.2016, 4, &[321]),
    ("SPACE", 0.4545, 4, &[0, 3, 132]),
    ("ALT", 0.7075, 4, &[333]),
    ("FN", 0.7905, 4, &[366]),
    ("MENU", 0.8735, 4, &[303]),
    ("CTRL", 0.9723, 4, &[327]),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trame() {
        assert_eq!(TOUCHES.len(), 61);
        let c = couleurs(&vec![[1, 2, 3]; TOUCHES.len()]);
        assert_eq!(c.len(), TRAME + 6);
        assert_eq!(&c[..6], &[0x73, 0x01, 0, 0, 0x12, 0]);
        // ESC à l'octet 123 de la trame
        assert_eq!(&c[6 + 123..6 + 126], &[1, 2, 3]);
        let p = paquet(ECRIRE_COULEURS, &c);
        assert_eq!(p.len(), 1025);
        assert_eq!(&p[..4], &[0, 0x08, 0x06, 0x01]);
    }
}
