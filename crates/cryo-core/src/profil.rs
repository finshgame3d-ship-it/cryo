//! Géométrie et encodage des écrans Thermalright, d'après l'octet « PM »
//! (modèle) et « SUB » (variante) que l'écran donne à la poignée de main.
//!
//! Tables reprises de thermalright-trcc-linux (GPL-3.0-or-later,
//! `core/protocol.py`), elles-mêmes relevées dans TRCC : le PM donne un code
//! « FBL », le FBL donne la définition, le format (RGB565 ou JPEG), l'ordre
//! des octets et la rotation à appliquer avant l'envoi.

/// Comment encoder les images pour un écran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Profil {
    /// Définition « native » (sens du fil avant rotation utilisateur).
    pub largeur: u32,
    pub hauteur: u32,
    /// Images en JPEG plutôt qu'en RGB565.
    pub jpeg: bool,
    /// RGB565 octet de poids fort en premier.
    pub gros_boutiste: bool,
    /// Le panneau est câblé tourné : rotation fixe `base` (± orientation).
    pub tourne: bool,
    pub base: u32,
    /// L'orientation utilisateur s'applique en sens inverse.
    pub inverse: bool,
    /// Code FBL (diagnostic).
    pub fbl: u32,
}

impl Profil {
    const fn n(fbl: u32, largeur: u32, hauteur: u32) -> Self {
        Self { largeur, hauteur, jpeg: false, gros_boutiste: false, tourne: false, base: 0, inverse: true, fbl }
    }
    const fn jpeg(mut self) -> Self { self.jpeg = true; self }
    const fn gb(mut self) -> Self { self.gros_boutiste = true; self }
    const fn tourne(mut self) -> Self { self.tourne = true; self }

    /// Rotation horaire (0/90/180/270) à appliquer au canevas, dessiné dans
    /// l'orientation choisie par l'utilisateur, avant de l'envoyer.
    pub fn angle_fil(&self, orientation: u32) -> u32 {
        let o = orientation % 360;
        if self.tourne {
            let signe = if self.inverse { 360 - o } else { o };
            (self.base + signe) % 360
        } else {
            (360 - o) % 360
        }
    }

    /// Taille du canevas à dessiner pour une orientation (paysage ou portrait).
    pub fn canevas(&self, orientation: u32) -> (u32, u32) {
        let (l, h) = self.taille_affichee();
        if orientation % 180 == 0 { (l, h) } else { (h, l) }
    }

    /// Définition telle que l'utilisateur la voit à 0° : un panneau câblé
    /// tourné de 90° (le 320×240 du Frozen Warframe) reste « paysage ».
    pub fn taille_affichee(&self) -> (u32, u32) {
        (self.largeur, self.hauteur)
    }
}

/// FBL -> profil (avant la résolution par PM des FBL partagés).
fn profil_fbl(fbl: u32) -> Option<Profil> {
    Some(match fbl {
        36 | 37 => Profil::n(fbl, 240, 240),
        49 => Profil::n(fbl, 320, 240).gb().tourne(),
        50..=53 | 58 => Profil::n(fbl, 320, 240).tourne(),
        54 => Profil::n(fbl, 360, 360).jpeg(),
        59 => Profil::n(fbl, 640, 172).tourne(),
        60 => Profil::n(fbl, 320, 176).tourne(),
        64 => Profil::n(fbl, 640, 480).tourne(),
        72 | 129 => Profil::n(fbl, 480, 480),
        100..=102 => Profil::n(fbl, 320, 320).gb(),
        114 => Profil::n(fbl, 1600, 720).jpeg().tourne(),
        128 => Profil::n(fbl, 1280, 480).jpeg().tourne(),
        192 => Profil::n(fbl, 1920, 462).jpeg().tourne(),
        224 => Profil::n(fbl, 854, 480).jpeg().tourne(),
        _ => return None,
    })
}

/// PM (et SUB) -> FBL. Par défaut le PM est le FBL.
pub fn pm_vers_fbl(pm: u8, sub: u8) -> u32 {
    match (pm, sub) {
        (1, 48) => return 114,
        (1, 49) => return 192,
        _ => {}
    }
    match pm {
        5 | 50 => 50,
        7 | 14 => 64,
        9..=13 | 15..=18 | 20 => 224,
        32 => 100,
        63 | 64 => 114,
        65 | 66 | 68 | 69 => 192,
        p => p as u32,
    }
}

/// Le PM est-il connu de la table (sinon : valeur par défaut de la famille) ?
pub fn pm_connu(pm: u8, sub: u8) -> bool {
    matches!((pm, sub), (1, 48) | (1, 49))
        || matches!(pm, 5 | 7 | 9..=18 | 20 | 32 | 50 | 63..=66 | 68 | 69)
}

/// Rotation d'encodage par (définition, format), avec ses variantes par SUB.
fn rotation(l: u32, h: u32, jpeg: bool, sub: u8) -> (u32, bool) {
    let (base, inverse, autre, subs): (u32, bool, Option<u32>, &[u8]) = match (l, h, jpeg) {
        (320, 320, true) | (480, 480, true) | (320, 240, true) | (640, 480, true) | (360, 360, true)
        | (640, 172, true) => (0, true, None, &[]),
        (1600, 720, true) => (180, true, Some(0), &[3]),
        (854, 480, true) | (800, 480, true) => (0, false, None, &[]),
        (1280, 480, true) => (0, true, Some(90), &[2]),
        (960, 320, true) => (180, true, Some(0), &[0, 1, 2, 3, 4]),
        (960, 540, true) => (0, true, Some(180), &[5, 7]),
        (1920, 462, true) | (1920, 440, true) => (180, true, Some(0), &[2, 3, 4]),
        (240, 240, false) | (320, 320, false) | (360, 360, false) | (480, 480, false) => (0, true, None, &[]),
        (640, 172, false) => (270, true, Some(90), &[5]),
        // Défaut de TRCC : panneau câblé à 90°
        _ => (90, true, None, &[]),
    };
    match autre {
        Some(a) if subs.contains(&sub) => (a, inverse),
        _ => (base, inverse),
    }
}

/// Profil complet d'un écran à partir de son PM / SUB.
pub fn profil(pm: u8, sub: u8) -> Profil {
    let fbl = pm_vers_fbl(pm, sub);
    profil_depuis_fbl(fbl, pm, sub)
}

/// Profil depuis un FBL déjà connu (écrans SCSI : l'octet lu est le FBL).
pub fn profil_depuis_fbl(fbl: u32, pm: u8, sub: u8) -> Profil {
    let mut p = profil_fbl(fbl).unwrap_or(Profil::n(fbl, 320, 320).gb());
    // FBL partagés : le PM tranche
    if fbl == 224 {
        (p.largeur, p.hauteur) = match pm {
            10 | 16 => (960, 540),
            12 => (800, 480),
            13 | 17 | 18 => (960, 320),
            15 => (640, 172),
            _ => (854, 480),
        };
    } else if fbl == 192 {
        (p.largeur, p.hauteur) = match pm {
            68 => (1280, 480),
            69 => (1920, 440),
            _ => (1920, 462),
        };
    }
    // FBL 54 : la variante SUB 4 est en RGB565
    if fbl == 54 && sub == 4 {
        p.jpeg = false;
    }
    let (base, inverse) = rotation(p.largeur, p.hauteur, p.jpeg, sub);
    p.base = base;
    p.inverse = inverse;
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_warframe_comme_avant() {
        // PM 51 : 320×240 câblé à 90°, RGB565 ; angle = 90 - orientation
        let p = profil(51, 0);
        assert_eq!((p.largeur, p.hauteur, p.jpeg), (320, 240, false));
        for (o, a) in [(0, 90), (90, 0), (180, 270), (270, 180)] {
            assert_eq!(p.angle_fil(o), a, "orientation {o}");
        }
        assert_eq!(p.canevas(90), (240, 320));
    }

    #[test]
    fn grands_ecrans() {
        let t = profil(128, 0);
        assert_eq!((t.largeur, t.hauteur, t.jpeg), (1280, 480, true));
        assert_eq!(t.angle_fil(0), 0);
        let t = profil(68, 0);
        assert_eq!((t.largeur, t.hauteur), (1280, 480));
        let c = profil(13, 0);
        assert_eq!((c.largeur, c.hauteur, c.base), (960, 320, 0)); // SUB 0 -> variante
        let c = profil(13, 6);
        assert_eq!(c.base, 180);
        let carre = profil(72, 0);
        assert_eq!((carre.largeur, carre.hauteur, carre.tourne), (480, 480, false));
        assert_eq!(carre.angle_fil(90), 270);
        let inconnu = profil(200, 0);
        assert_eq!((inconnu.largeur, inconnu.hauteur, inconnu.gros_boutiste), (320, 320, true));
    }
}
