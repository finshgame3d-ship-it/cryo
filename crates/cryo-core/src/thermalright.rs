//! Écrans Thermalright : les cinq protocoles LCD de TRCC.
//!
//! | Famille   | USB                               | Lien          |
//! |-----------|-----------------------------------|---------------|
//! | HID type 2| 0416:5302                         | HID           |
//! | HID type 3| 0416:5406, 0418:5303, 0418:5304   | HID           |
//! | Bulk      | 87AD:70DB                         | USB bulk      |
//! | LY        | 0416:5408, 0416:5409              | USB bulk      |
//! | SCSI      | 0402:3922, 87CD:70DB              | disque USB    |
//!
//! Trames reprises de thermalright-trcc-linux (GPL-3.0-or-later,
//! `adapters/device/*.py`), qui les a relevées dans TRCC. Seul le type 2 en
//! 320×240 a été vérifié sur un vrai écran avec Cryo.

use std::thread::sleep;
use std::time::Duration;

use crate::ecrans::{charge_utile, Ecran, Lien};
use crate::encodage::MAGIC;
use crate::erreur::{Erreur, Resultat};
use crate::image::Image;
use crate::profil::{self, Profil};

fn hex(b: &[u8]) -> String {
    b.iter().take(16).map(|x| format!("{x:02x}")).collect::<Vec<_>>().join(" ")
}

fn le32(v: u32) -> [u8; 4] {
    v.to_le_bytes()
}

// ---------------------------------------------------------------- HID type 2

/// Poignée de main type 2 : `DA DB DC DD`, commande 1 à l'octet 12, 512 octets.
pub fn init_type2() -> Vec<u8> {
    let mut p = vec![0u8; 512];
    p[..4].copy_from_slice(&MAGIC);
    p[12] = 0x01;
    p
}

/// Trame type 2 : en-tête de 20 octets, données, zéros jusqu'à 512.
pub fn trame_type2(donnees: &[u8], profil: &Profil) -> Vec<u8> {
    let est_jpeg = donnees.len() >= 2 && donnees[..2] == [0xFF, 0xD8];
    let mut t = Vec::with_capacity(donnees.len() + 532);
    t.extend_from_slice(&MAGIC);
    t.extend_from_slice(&[0x02, 0x00]);
    if est_jpeg {
        t.extend_from_slice(&[0x00, 0x00]);
        t.extend_from_slice(&(profil.largeur as u16).to_le_bytes());
        t.extend_from_slice(&(profil.hauteur as u16).to_le_bytes());
    } else {
        // TRCC écrit toujours 240×320 pour le RGB565
        t.extend_from_slice(&[0x01, 0x00]);
        t.extend_from_slice(&240u16.to_le_bytes());
        t.extend_from_slice(&320u16.to_le_bytes());
    }
    t.extend_from_slice(&[0x02, 0x00, 0x00, 0x00]);
    t.extend_from_slice(&le32(donnees.len() as u32));
    t.extend_from_slice(donnees);
    let reste = (512 - t.len() % 512) % 512;
    t.resize(t.len() + reste, 0);
    t
}

// ---------------------------------------------------------------- HID type 3

const F5_COMMANDE: [u8; 8] = [0xF5, 0x00, 0x01, 0x00, 0xBC, 0xFF, 0xB6, 0xC8];
const F5_IMAGE: [u8; 8] = [0xF5, 0x01, 0x01, 0x00, 0xBC, 0xFF, 0xB6, 0xC8];
const F5_IDENTITES: [u8; 3] = [0x36, 0x65, 0x66];

/// Poignée de main type 3 : 16 octets d'en-tête + 1024 zéros.
pub fn init_type3() -> Vec<u8> {
    let mut p = Vec::with_capacity(1040);
    p.extend_from_slice(&F5_COMMANDE);
    p.extend_from_slice(&[0, 0, 0, 0, 0x00, 0x04, 0x00, 0x00]);
    p.resize(1040, 0);
    p
}

/// Taille fixe des données d'une image type 3 selon l'identité du panneau.
pub fn taille_type3(identite: u8) -> usize {
    if identite == 0x36 { 153_600 } else { 204_800 }
}

/// Trame type 3 : préfixe F5 + taille, données complétées à la taille fixe.
pub fn trame_type3(donnees: &[u8], taille: usize) -> Vec<u8> {
    let mut t = Vec::with_capacity(16 + taille);
    t.extend_from_slice(&F5_IMAGE);
    t.extend_from_slice(&[0, 0, 0, 0]);
    t.extend_from_slice(&le32(taille as u32));
    t.extend_from_slice(&donnees[..donnees.len().min(taille)]);
    t.resize(16 + taille, 0);
    t
}

/// Écran HID Thermalright (type 2 ou 3).
pub struct HidLcd<L: Lien> {
    lien: L,
    type_: u8,
    profil: Profil,
    pm: u8,
    sub: u8,
    taille_t3: usize,
    /// Pixel 0000 en fin de ligne (comme les captures de TRCC, option).
    pub zero_fin_ligne: bool,
}

impl<L: Lien> HidLcd<L> {
    /// Ouvre et identifie le panneau (3 essais).
    pub fn connecter(mut lien: L, type_: u8) -> Resultat<Self> {
        let mut derniere = Vec::new();
        for _ in 0..3 {
            sleep(Duration::from_millis(50));
            let (init, taille) = if type_ == 2 { (init_type2(), 512) } else { (init_type3(), 1024) };
            lien.ecrire(&init)?;
            sleep(Duration::from_millis(200));
            let mut rep = lien.lire(taille, 5000)?;
            if type_ == 2 {
                if rep.len() > 5 && rep[0] == 0 && rep[1..5] == MAGIC {
                    rep.remove(0);
                }
                if rep.len() >= 6 && rep[..4] == MAGIC {
                    let (pm, sub) = (rep[5], rep[4]);
                    log::info!("Thermalright HID type 2 : PM={pm} SUB={sub}");
                    return Ok(Self { lien, type_, profil: profil::profil(pm, sub), pm, sub, taille_t3: 0, zero_fin_ligne: false });
                }
            } else {
                if rep.len() > 14 && rep[0] == 0 && F5_IDENTITES.contains(&rep[1]) {
                    rep.remove(0);
                }
                if rep.len() >= 14 && F5_IDENTITES.contains(&rep[0]) {
                    let fbl = rep[0] as u32 - 1;
                    log::info!("Thermalright HID type 3 : identité 0x{:02x} (FBL {fbl})", rep[0]);
                    return Ok(Self {
                        lien, type_, profil: profil::profil_depuis_fbl(fbl, fbl as u8, 0),
                        pm: fbl as u8, sub: 0, taille_t3: taille_type3(rep[0]), zero_fin_ligne: false,
                    });
                }
            }
            derniere = rep;
            sleep(Duration::from_millis(500));
        }
        Err(Erreur::PoigneeDeMain(format!("réponse invalide : {}", hex(&derniere))))
    }

    pub fn profil(&self) -> Profil {
        self.profil
    }
}

impl<L: Lien> Ecran for HidLcd<L> {
    fn nom(&self) -> String {
        format!("Thermalright {}×{} (HID type {}, PM {} SUB {})",
                self.profil.largeur, self.profil.hauteur, self.type_, self.pm, self.sub)
    }
    fn canevas(&self, orientation: u32) -> (u32, u32) {
        self.profil.canevas(orientation)
    }
    fn envoyer(&mut self, canevas: &Image, orientation: u32) -> Resultat<()> {
        let donnees = charge_utile(&self.profil, canevas, orientation, self.zero_fin_ligne)?;
        if self.type_ == 2 {
            self.lien.ecrire(&trame_type2(&donnees, &self.profil))?;
            sleep(Duration::from_millis(1));
        } else {
            self.lien.ecrire(&trame_type3(&donnees, self.taille_t3))?;
            let _accuse = self.lien.lire(16, 100)?;
        }
        Ok(())
    }
}

// ---------------------------------------------------------------- Bulk (87AD:70DB)

const BULK_MAGIC: [u8; 4] = [0x12, 0x34, 0x56, 0x78];

/// Poignée de main bulk : 64 octets, magie + 1 à l'octet 56.
pub fn init_bulk() -> Vec<u8> {
    let mut p = vec![0u8; 64];
    p[..4].copy_from_slice(&BULK_MAGIC);
    p[56] = 1;
    p
}

/// Profil d'un écran bulk / LY : PM inconnu de la table -> FBL 72 (480×480).
pub fn profil_bulk(pm: u8, sub: u8) -> Profil {
    let mut p = if profil::pm_connu(pm, sub) {
        profil::profil(pm, sub)
    } else {
        profil::profil_depuis_fbl(72, pm, sub)
    };
    p.jpeg = !matches!(pm, 32 | 50);
    if pm == 50 {
        p.gros_boutiste = true;
    }
    // Rotation recalculée pour le format retenu
    let r = profil::profil_depuis_fbl(p.fbl, pm, sub);
    if r.jpeg == p.jpeg {
        p.base = r.base;
        p.inverse = r.inverse;
    }
    // PM 6 : le firmware attend 180° de plus
    if pm == 6 && p.largeur == 480 && p.hauteur == 480 {
        p.base = (p.base + 180) % 360;
        p.tourne = true;
        p.inverse = true;
    }
    p
}

/// Trame bulk : en-tête de 64 octets (magie, commande 2 = JPEG / 3 = RGB565,
/// largeur, hauteur, 2 à l'octet 56, taille à l'octet 60) puis les données.
pub fn trame_bulk(donnees: &[u8], p: &Profil) -> Vec<u8> {
    let mut t = vec![0u8; 64];
    t[..4].copy_from_slice(&BULK_MAGIC);
    t[4..8].copy_from_slice(&le32(if p.jpeg { 2 } else { 3 }));
    t[8..12].copy_from_slice(&le32(p.largeur));
    t[12..16].copy_from_slice(&le32(p.hauteur));
    t[56..60].copy_from_slice(&le32(2));
    t[60..64].copy_from_slice(&le32(donnees.len() as u32));
    t.extend_from_slice(donnees);
    t
}

pub struct BulkLcd<L: Lien> {
    lien: L,
    profil: Profil,
    pm: u8,
    sub: u8,
}

impl<L: Lien> BulkLcd<L> {
    pub fn connecter(mut lien: L) -> Resultat<Self> {
        lien.ecrire(&init_bulk())?;
        let rep = lien.lire(1024, 1000)?;
        if rep.len() < 41 || rep[24] == 0 {
            return Err(Erreur::PoigneeDeMain(format!("bulk : réponse invalide ({} octets) {}", rep.len(), hex(&rep))));
        }
        let (pm, sub) = (rep[24], rep[36]);
        log::info!("Thermalright bulk : PM={pm} SUB={sub}");
        Ok(Self { lien, profil: profil_bulk(pm, sub), pm, sub })
    }
}

impl<L: Lien> Ecran for BulkLcd<L> {
    fn nom(&self) -> String {
        format!("Thermalright {}×{} (bulk, PM {} SUB {})", self.profil.largeur, self.profil.hauteur, self.pm, self.sub)
    }
    fn canevas(&self, orientation: u32) -> (u32, u32) {
        self.profil.canevas(orientation)
    }
    fn envoyer(&mut self, canevas: &Image, orientation: u32) -> Resultat<()> {
        let donnees = charge_utile(&self.profil, canevas, orientation, false)?;
        self.lien.ecrire(&trame_bulk(&donnees, &self.profil))
    }
}

// ---------------------------------------------------------------- LY (0416:5408/5409)

pub const PID_LY: u16 = 0x5408;

/// Poignée de main LY : `02 FF … 01 …` puis 2032 zéros (2048 octets).
pub fn init_ly() -> Vec<u8> {
    let mut p = vec![0u8; 2048];
    p[0] = 0x02;
    p[1] = 0xFF;
    p[8] = 0x01;
    p
}

/// (PM, SUB) d'après la réponse LY, comme TRCC.
pub fn pm_sub_ly(pid: u16, rep: &[u8]) -> (u8, u8) {
    let brut_sub = rep.get(22).copied().unwrap_or(0);
    if pid == PID_LY {
        let r = if rep[20] <= 3 { 1 } else { rep[20] };
        (64u8.wrapping_add(r), brut_sub.wrapping_add(1))
    } else {
        (49u8.wrapping_add(rep[20]), brut_sub)
    }
}

/// Trame LY : paquets de 512 octets (16 d'en-tête + 496 de données).
pub fn trame_ly(donnees: &[u8], pid: u16) -> Vec<u8> {
    let total = donnees.len();
    let n = total / 496 + 1;
    let commande = if pid == PID_LY { 1u8 } else { 2 };
    let mut t = vec![0u8; n * 512];
    for i in 0..n {
        let o = i * 512;
        let longueur = if i == n - 1 { total % 496 } else { 496 };
        t[o] = 0x01;
        t[o + 1] = 0xFF;
        t[o + 2..o + 6].copy_from_slice(&le32(total as u32));
        t[o + 6..o + 8].copy_from_slice(&(longueur as u16).to_le_bytes());
        t[o + 8] = commande;
        t[o + 9..o + 11].copy_from_slice(&(n as u16).to_le_bytes());
        t[o + 11..o + 13].copy_from_slice(&(i as u16).to_le_bytes());
        let src = i * 496;
        t[o + 16..o + 16 + longueur].copy_from_slice(&donnees[src..src + longueur]);
    }
    // Le 5408 veut un nombre de paquets multiple de 4
    if pid == PID_LY && n % 4 != 0 {
        t.resize((n + 4 - n % 4) * 512, 0);
    }
    t
}

pub struct LyLcd<L: Lien> {
    lien: L,
    pid: u16,
    profil: Profil,
    pm: u8,
    sub: u8,
}

impl<L: Lien> LyLcd<L> {
    pub fn connecter(mut lien: L, pid: u16) -> Resultat<Self> {
        lien.ecrire(&init_ly())?;
        let rep = lien.lire(512, 1000)?;
        if rep.len() < 37 || rep[0] != 3 || rep[1] != 0xFF || rep[8] != 1 {
            return Err(Erreur::PoigneeDeMain(format!("LY : réponse invalide {}", hex(&rep))));
        }
        let (pm, sub) = pm_sub_ly(pid, &rep);
        log::info!("Thermalright LY : PM={pm} SUB={sub}");
        Ok(Self { lien, pid, profil: profil_bulk(pm, sub), pm, sub })
    }
}

impl<L: Lien> Ecran for LyLcd<L> {
    fn nom(&self) -> String {
        format!("Thermalright {}×{} (LY, PM {} SUB {})", self.profil.largeur, self.profil.hauteur, self.pm, self.sub)
    }
    fn canevas(&self, orientation: u32) -> (u32, u32) {
        self.profil.canevas(orientation)
    }
    fn envoyer(&mut self, canevas: &Image, orientation: u32) -> Resultat<()> {
        let donnees = charge_utile(&self.profil, canevas, orientation, false)?;
        self.lien.ecrire(&trame_ly(&donnees, self.pid))?;
        let _accuse = self.lien.lire(512, 1000)?;
        Ok(())
    }
}

// ---------------------------------------------------------------- SCSI (disque USB)

/// Commande SCSI « fabricant » de 16 octets : code (4 octets), 8 zéros, taille.
pub fn cdb_scsi(commande: u32, taille: u32) -> [u8; 16] {
    let mut c = [0u8; 16];
    c[..4].copy_from_slice(&le32(commande));
    c[12..].copy_from_slice(&le32(taille));
    c
}

/// Morceaux d'une image SCSI : (commande, taille).
pub fn morceaux_scsi(largeur: u32, hauteur: u32) -> Vec<(u32, u32)> {
    let pixels = largeur * hauteur;
    let morceau = if pixels <= 76_800 { 0xE100 } else { 0x10000 };
    let total = pixels * 2;
    let (mut v, mut o, mut i) = (Vec::new(), 0u32, 0u32);
    while o < total {
        let t = morceau.min(total - o);
        v.push((0x101F5 | (i << 24), t));
        o += t;
        i += 1;
    }
    v
}

/// Accès SCSI brut (DeviceIoControl sous Windows).
pub trait LienScsi: Send {
    /// Commande qui lit `taille` octets.
    fn lire(&mut self, cdb: &[u8; 16], taille: usize) -> Resultat<Vec<u8>>;
    /// Commande qui écrit `donnees`.
    fn ecrire(&mut self, cdb: &[u8; 16], donnees: &[u8]) -> Resultat<()>;
}

pub struct ScsiLcd<L: LienScsi> {
    lien: L,
    profil: Profil,
    fbl: u32,
}

impl<L: LienScsi> ScsiLcd<L> {
    pub fn connecter(mut lien: L) -> Resultat<Self> {
        let mut rep = Vec::new();
        for _ in 0..5 {
            rep = lien.lire(&cdb_scsi(0xF5, 0xE100), 0xE100)?;
            // Signature de démarrage : l'écran n'est pas encore prêt
            if rep.len() >= 8 && rep[4..8] == [0xA1, 0xA2, 0xA3, 0xA4] {
                sleep(Duration::from_secs(3));
            } else {
                break;
            }
        }
        let fbl = rep.first().copied().map(u32::from).unwrap_or(100);
        sleep(Duration::from_secs(1));
        lien.ecrire(&cdb_scsi(0x1F5, 0xE100), &vec![0u8; 0xE100])?;
        sleep(Duration::from_millis(100));
        let mut profil = profil::profil_depuis_fbl(fbl, fbl as u8, 0);
        if fbl == 51 {
            profil.gros_boutiste = true;
        }
        // Le SCSI envoie toujours du RGB565
        profil.jpeg = false;
        log::info!("Thermalright SCSI : FBL {fbl} → {}×{}", profil.largeur, profil.hauteur);
        Ok(Self { lien, profil, fbl })
    }
}

impl<L: LienScsi> Ecran for ScsiLcd<L> {
    fn nom(&self) -> String {
        format!("Thermalright {}×{} (SCSI, FBL {})", self.profil.largeur, self.profil.hauteur, self.fbl)
    }
    fn canevas(&self, orientation: u32) -> (u32, u32) {
        self.profil.canevas(orientation)
    }
    fn envoyer(&mut self, canevas: &Image, orientation: u32) -> Resultat<()> {
        let mut donnees = charge_utile(&self.profil, canevas, orientation, false)?;
        let total = (self.profil.largeur * self.profil.hauteur * 2) as usize;
        donnees.resize(total, 0);
        let mut o = 0usize;
        for (commande, taille) in morceaux_scsi(self.profil.largeur, self.profil.hauteur) {
            let t = taille as usize;
            self.lien.ecrire(&cdb_scsi(commande, taille), &donnees[o..o + t])?;
            o += t;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Faux lien : enregistre les écritures, rend des réponses préparées.
    #[derive(Default)]
    struct Faux {
        ecrit: Vec<Vec<u8>>,
        reponses: VecDeque<Vec<u8>>,
    }
    impl Lien for Faux {
        fn ecrire(&mut self, d: &[u8]) -> Resultat<()> {
            self.ecrit.push(d.to_vec());
            Ok(())
        }
        fn lire(&mut self, _t: usize, _d: u32) -> Resultat<Vec<u8>> {
            Ok(self.reponses.pop_front().unwrap_or_default())
        }
    }

    #[test]
    fn type2_identique_a_l_ancien_encodage() {
        // Même trame que le chemin historique validé sur le Frozen Warframe
        let mut rep = vec![0u8; 512];
        rep[..4].copy_from_slice(&MAGIC);
        rep[5] = 51;
        rep[12] = 1;
        let lien = Faux { reponses: VecDeque::from([rep]), ..Default::default() };
        let mut e = HidLcd::connecter(lien, 2).unwrap();
        assert_eq!(e.canevas(0), (320, 240));
        let img = Image::depuis_fn(320, 240, |x, y| [x as u8, y as u8, (x ^ y) as u8]);
        e.envoyer(&img, 0).unwrap();
        let ancien = crate::encodage::encoder_image(&img, crate::OptionsEncodage::default()).unwrap();
        assert_eq!(e.lien.ecrit.last().unwrap(), &ancien);
    }

    #[test]
    fn type2_grand_ecran_en_jpeg() {
        let mut rep = vec![0u8; 512];
        rep[..4].copy_from_slice(&MAGIC);
        rep[5] = 128; // Trofeo Vision 1280×480
        let lien = Faux { reponses: VecDeque::from([rep]), ..Default::default() };
        let mut e = HidLcd::connecter(lien, 2).unwrap();
        assert_eq!(e.canevas(0), (1280, 480));
        e.envoyer(&Image::unie(1280, 480, [200, 30, 30]), 0).unwrap();
        let t = e.lien.ecrit.last().unwrap();
        assert_eq!(&t[..8], &[0xDA, 0xDB, 0xDC, 0xDD, 2, 0, 0, 0]);
        assert_eq!(u16::from_le_bytes([t[8], t[9]]), 1280);
        assert_eq!(&t[20..22], &[0xFF, 0xD8], "JPEG");
        assert_eq!(t.len() % 512, 0);
    }

    #[test]
    fn type3_poignee_et_trame() {
        let mut rep = vec![0u8; 1024];
        rep[0] = 0x65; // FBL 100 : 320×320
        let lien = Faux { reponses: VecDeque::from([rep]), ..Default::default() };
        let mut e = HidLcd::connecter(lien, 3).unwrap();
        assert_eq!(e.lien.ecrit[0].len(), 1040);
        assert_eq!(e.canevas(0), (320, 320));
        e.envoyer(&Image::unie(320, 320, [0, 0, 255]), 0).unwrap();
        let t = e.lien.ecrit.last().unwrap();
        assert_eq!(t.len(), 16 + 204_800);
        assert_eq!(&t[..8], &F5_IMAGE);
        // RGB565 gros boutiste : bleu pur = 0x001F
        assert_eq!(&t[16..18], &[0x00, 0x1F]);
    }

    #[test]
    fn bulk_et_ly() {
        let p = profil_bulk(7, 0); // 640×480
        assert_eq!((p.largeur, p.hauteur, p.jpeg), (640, 480, true));
        let p = profil_bulk(99, 0); // inconnu -> 480×480
        assert_eq!((p.largeur, p.hauteur), (480, 480));
        let t = trame_bulk(&[1, 2, 3], &p);
        assert_eq!(&t[..8], &[0x12, 0x34, 0x56, 0x78, 2, 0, 0, 0]);
        assert_eq!(t.len(), 67);

        let mut rep = vec![0u8; 64];
        rep[20] = 4;
        assert_eq!(pm_sub_ly(PID_LY, &rep), (68, 1)); // 1280×480
        let t = trame_ly(&vec![7u8; 1000], PID_LY);
        assert_eq!(t.len(), 4 * 512); // 3 paquets arrondis à 4
        assert_eq!(&t[..2], &[0x01, 0xFF]);
        assert_eq!(u16::from_le_bytes([t[6], t[7]]), 496);
        assert_eq!(u16::from_le_bytes([t[1024 + 6], t[1024 + 7]]), 1000 % 496);
    }

    #[test]
    fn scsi_morceaux() {
        let m = morceaux_scsi(320, 320);
        assert_eq!(m.len(), 4); // 204 800 octets en morceaux de 64 Kio
        assert_eq!(m[1].0, 0x0101_01F5);
        assert_eq!(m.iter().map(|x| x.1).sum::<u32>(), 204_800);
        assert_eq!(cdb_scsi(0xF5, 0xE100)[12..], [0x00, 0xE1, 0, 0]);
    }
}
