//! Écrans Lian Li : ventilateurs à écran (UNI FAN TL LCD, SL V3 / TL V2
//! LCD, TL Flex), AIO (HydroShift, Galahad II, HydroShift II) et écrans de
//! boîtier (Universal Screen 8.8", Vision 9.2", Lancool 207 Digital).
//!
//! Protocoles repris de lian-li-linux (licence MIT, © sgtaziz et
//! contributeurs), réécrits pour Cryo. Aucun n'est testé sur du vrai
//! matériel par Cryo : ils sont « à l'essai ».

use crate::ecrans::{jpeg, Ecran, Lien};
use crate::encodage::{ajuster_dans, tourner_horaire};
use crate::erreur::{Erreur, Resultat};
use crate::image::Image;

// ------------------------------------------------------------ chiffrement

/// Clé (et vecteur initial) DES des en-têtes Lian Li.
const CLE_DES: [u8; 8] = *b"slv3tuzx";

/// DES-CBC avec remplissage PKCS#7, comme L-Connect.
fn des_cbc(donnees: &[u8]) -> Vec<u8> {
    use des::cipher::{BlockEncrypt, KeyInit};
    let chiffre = des::Des::new_from_slice(&CLE_DES).expect("clé DES de 8 octets");
    let reste = 8 - donnees.len() % 8;
    let mut v = donnees.to_vec();
    v.extend(std::iter::repeat_n(reste as u8, reste));
    let mut prec = CLE_DES;
    for bloc in v.chunks_exact_mut(8) {
        for (b, p) in bloc.iter_mut().zip(prec) {
            *b ^= p;
        }
        let mut b = des::cipher::generic_array::GenericArray::clone_from_slice(bloc);
        chiffre.encrypt_block(&mut b);
        bloc.copy_from_slice(&b);
        prec.copy_from_slice(bloc);
    }
    v
}

/// En-têtes chiffrés (commande, horodatage, paramètres).
pub struct Entetes {
    debut: std::time::Instant,
    dernier: u32,
}

pub const CMD_VERSION: u8 = 0x0A;
pub const CMD_LUMINOSITE: u8 = 0x0E;
pub const CMD_IMAGES_SECONDE: u8 = 0x0F;
pub const CMD_HORLOGE: u8 = 0x33;
pub const CMD_ARRET_HORLOGE: u8 = 0x34;
pub const CMD_JPEG: u8 = 0x65;
pub const CMD_PNG: u8 = 0x66;
pub const CMD_ARRET_LECTURE: u8 = 0x7B;
pub const CMD_REVISION: u8 = 0x80;

impl Default for Entetes {
    fn default() -> Self {
        Self { debut: std::time::Instant::now(), dernier: 0 }
    }
}

impl Entetes {
    fn horodatage(&mut self) -> u32 {
        let t = self.debut.elapsed().as_millis() as u32;
        self.dernier = if t <= self.dernier { self.dernier + 1 } else { t };
        self.dernier
    }

    /// En-tête « classique » (écrans bulk SL V3 / TL V2) : 512 octets.
    pub fn classique(&mut self, cmd: u8, params: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 504];
        b[0] = cmd;
        b[2] = 0x1A;
        b[3] = 0x6D;
        let t = self.horodatage();
        b[4..8].copy_from_slice(&t.to_le_bytes());
        let n = params.len().min(496);
        b[8..8 + n].copy_from_slice(&params[..n]);
        des_cbc(&b)
    }

    /// En-tête WinUSB (HydroShift II, Universal Screen…) : 512 octets,
    /// marque A1 1A à la fin.
    pub fn winusb(&mut self, cmd: u8, params: &[u8]) -> Vec<u8> {
        let mut b = vec![0u8; 500];
        b[0] = cmd;
        b[2] = 0x1A;
        b[3] = 0x6D;
        let t = self.horodatage();
        b[4..8].copy_from_slice(&t.to_le_bytes());
        let n = params.len().min(492);
        b[8..8 + n].copy_from_slice(&params[..n]);
        let chiffre = des_cbc(&b);
        let mut v = vec![0u8; 512];
        v[..504].copy_from_slice(&chiffre);
        v[510] = 0xA1;
        v[511] = 0x1A;
        v
    }

    /// Mise à l'heure de l'horloge de l'écran (mode 2 : cachée).
    fn horloge(&mut self) -> Vec<u8> {
        let maintenant = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        let (a, mo, j, h, mi, s) = date_utc(maintenant);
        self.winusb(CMD_HORLOGE, &[(a >> 8) as u8, a as u8, mo, j, h, mi, s, 2])
    }
}

/// Date UTC depuis l'époque Unix (l'écran n'affiche pas son horloge).
fn date_utc(secs: u64) -> (u16, u8, u8, u8, u8, u8) {
    let jours = (secs / 86400) as i64;
    let r = secs % 86400;
    // Algorithme de H. Hinnant (jours -> date civile)
    let z = jours + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y as u16, m as u8, d as u8, (r / 3600) as u8, (r % 3600 / 60) as u8, (r % 60) as u8)
}

/// PNG entièrement transparent (calque du dessus vidé). Palette 1 bit et
/// compression « stockée » : petit et sans dépendance.
pub fn png_transparent(l: u32, h: u32) -> Vec<u8> {
    fn crc(donnees: &[u8]) -> u32 {
        let mut c = 0xFFFF_FFFFu32;
        for &b in donnees {
            c ^= b as u32;
            for _ in 0..8 {
                c = if c & 1 != 0 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            }
        }
        !c
    }
    fn morceau(v: &mut Vec<u8>, genre: &[u8; 4], d: &[u8]) {
        v.extend_from_slice(&(d.len() as u32).to_be_bytes());
        let mut c = genre.to_vec();
        c.extend_from_slice(d);
        v.extend_from_slice(&c);
        v.extend_from_slice(&crc(&c).to_be_bytes());
    }
    let ligne = 1 + l.div_ceil(8) as usize;
    let brut = vec![0u8; ligne * h as usize];
    // zlib : blocs « stockés » de 65535 octets au plus
    let mut z = vec![0x78, 0x01];
    let blocs: Vec<&[u8]> = brut.chunks(65535).collect();
    for (i, b) in blocs.iter().enumerate() {
        z.push(u8::from(i + 1 == blocs.len()));
        z.extend_from_slice(&(b.len() as u16).to_le_bytes());
        z.extend_from_slice(&(!(b.len() as u16)).to_le_bytes());
        z.extend_from_slice(b);
    }
    let (mut a, mut b) = (1u32, 0u32);
    for &x in &brut {
        a = (a + x as u32) % 65521;
        b = (b + a) % 65521;
    }
    z.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut v = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = l.to_be_bytes().to_vec();
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[1, 3, 0, 0, 0]); // 1 bit, palette
    morceau(&mut v, b"IHDR", &ihdr);
    morceau(&mut v, b"PLTE", &[0, 0, 0]);
    morceau(&mut v, b"tRNS", &[0]);
    morceau(&mut v, b"IDAT", &z);
    morceau(&mut v, b"IEND", &[]);
    v
}

/// Canevas ajusté à l'écran puis tourné (l'écran n'a pas de rotation
/// matérielle utilisée ici).
fn prepare(canevas: &Image, l: u32, h: u32, orientation: u32) -> Image {
    let (cl, ch) = if orientation % 180 == 90 { (h, l) } else { (l, h) };
    let img = if (canevas.largeur, canevas.hauteur) != (cl, ch) { ajuster_dans(canevas, cl, ch) } else { canevas.clone() };
    tourner_horaire(&img, orientation % 360)
}

fn canevas_pour(l: u32, h: u32, orientation: u32) -> (u32, u32) {
    if orientation % 180 == 90 { (h, l) } else { (l, h) }
}

// ------------------------------------------------- HID : paquets à en-tête

/// Paquet HID Lian Li : [rapport, commande, taille totale (4, BE),
/// numéro (3, BE), longueur (2, BE), données…], complété à `taille`.
pub fn paquet_hid(rapport: u8, taille: usize, cmd: u8, total: u32, numero: u32, donnees: &[u8]) -> Vec<u8> {
    let mut p = vec![0u8; taille];
    p[0] = rapport;
    p[1] = cmd;
    p[2..6].copy_from_slice(&total.to_be_bytes());
    p[6..9].copy_from_slice(&numero.to_be_bytes()[1..]);
    let n = donnees.len().min(taille - 11);
    p[9..11].copy_from_slice(&(n as u16).to_be_bytes());
    p[11..11 + n].copy_from_slice(&donnees[..n]);
    p
}

/// Tous les paquets d'un envoi découpé.
pub fn paquets_hid(rapport: u8, taille: usize, cmd: u8, donnees: &[u8]) -> Vec<Vec<u8>> {
    if donnees.is_empty() {
        return vec![paquet_hid(rapport, taille, cmd, 0, 0, &[])];
    }
    donnees.chunks(taille - 11).enumerate()
        .map(|(i, m)| paquet_hid(rapport, taille, cmd, donnees.len() as u32, i as u32, m))
        .collect()
}

/// Ventilateur UNI FAN TL LCD (04FC:7393) : 400×400, rapports de 512 octets.
pub struct TlLcd<L: Lien> {
    lien: L,
}

impl<L: Lien> TlLcd<L> {
    const CMD_REGLAGE: u8 = 64;
    const CMD_JPEG_FLUX: u8 = 0x46;

    pub fn connecter(mut lien: L) -> Resultat<Self> {
        // Réglages : mode « réglage », luminosité 100, 30 images/s, pas de rotation
        let reglage = [5, 0, 0, 0, 100, 30, 0, 0, 0, 0, 0];
        lien.ecrire(&paquet_hid(0x02, 512, Self::CMD_REGLAGE, reglage.len() as u32, 0, &reglage))?;
        let _ = lien.lire(64, 500);
        Ok(Self { lien })
    }
}

impl<L: Lien> Ecran for TlLcd<L> {
    fn nom(&self) -> String {
        "Lian Li UNI FAN TL LCD 400×400".into()
    }
    fn canevas(&self, o: u32) -> (u32, u32) {
        canevas_pour(400, 400, o)
    }
    fn envoyer(&mut self, canevas: &Image, o: u32) -> Resultat<()> {
        let j = jpeg(&prepare(canevas, 400, 400, o), 90)?;
        for p in paquets_hid(0x02, 512, Self::CMD_JPEG_FLUX, &j) {
            self.lien.ecrire(&p)?;
        }
        Ok(())
    }
}

/// AIO HydroShift LCD et Galahad II LCD / Vision : 480×480, rapports de
/// 1024 octets (rapport 2).
pub struct AioHid<L: Lien> {
    lien: L,
    nom: &'static str,
}

impl<L: Lien> AioHid<L> {
    const CMD_ECRAN: u8 = 0x0C;
    const CMD_JPEG: u8 = 0x0E;

    pub fn connecter(mut lien: L, nom: &'static str) -> Resultat<Self> {
        // Mode « application » (images envoyées par le PC), luminosité 100, 24 images/s
        let reglage = [1, 100, 0, 0, 0, 0, 0, 24];
        for p in paquets_hid(0x02, 1024, Self::CMD_ECRAN, &reglage) {
            lien.ecrire(&p)?;
        }
        let _ = lien.lire(64, 200);
        Ok(Self { lien, nom })
    }
}

impl<L: Lien> Ecran for AioHid<L> {
    fn nom(&self) -> String {
        format!("Lian Li {} 480×480", self.nom)
    }
    fn canevas(&self, o: u32) -> (u32, u32) {
        canevas_pour(480, 480, o)
    }
    fn envoyer(&mut self, canevas: &Image, o: u32) -> Resultat<()> {
        let j = jpeg(&prepare(canevas, 480, 480, o), 85)?;
        if j.len() > 153_600 {
            return Err(Erreur::Envoi(format!("image trop lourde ({} octets)", j.len())));
        }
        for p in paquets_hid(0x02, 1024, Self::CMD_JPEG, &j) {
            self.lien.ecrire(&p)?;
        }
        let _ = self.lien.lire(64, 20); // accusé de réception
        Ok(())
    }
}

// ------------------------------------------------------- USB bulk chiffré

/// Ventilateurs SL V3 / TL V2 LCD sans fil (1CBE:0005 / 0006) : 400×400,
/// branchés en USB pour l'écran. Trame de 102 400 octets (en-tête + JPEG).
pub struct Slv3Lcd<L: Lien> {
    lien: L,
    entetes: Entetes,
}

impl<L: Lien> Slv3Lcd<L> {
    pub fn connecter(mut lien: L) -> Resultat<Self> {
        let mut e = Entetes::default();
        lien.ecrire(&e.winusb(CMD_REVISION, &[]))?;
        let _ = lien.lire(512, 50);
        lien.ecrire(&e.classique(CMD_IMAGES_SECONDE, &[120]))?;
        let _ = lien.lire(512, 500);
        lien.ecrire(&e.classique(CMD_VERSION, &[]))?;
        let _ = lien.lire(512, 500);
        Ok(Self { lien, entetes: e })
    }
}

impl<L: Lien> Ecran for Slv3Lcd<L> {
    fn nom(&self) -> String {
        "Lian Li SL V3 / TL V2 LCD 400×400".into()
    }
    fn canevas(&self, o: u32) -> (u32, u32) {
        canevas_pour(400, 400, o)
    }
    fn envoyer(&mut self, canevas: &Image, o: u32) -> Resultat<()> {
        let mut q = 90;
        let mut j = jpeg(&prepare(canevas, 400, 400, o), q)?;
        while j.len() > 102_400 - 512 && q > 40 {
            q -= 15;
            j = jpeg(&prepare(canevas, 400, 400, o), q)?;
        }
        let mut trame = vec![0u8; 102_400];
        trame[..512].copy_from_slice(&self.entetes.classique(CMD_JPEG, &(j.len() as u32).to_be_bytes()));
        let n = j.len().min(102_400 - 512);
        trame[512..512 + n].copy_from_slice(&j[..n]);
        self.lien.ecrire(&trame)?;
        let _ = self.lien.lire(512, 200);
        Ok(())
    }
}

/// Écran WinUSB Lian Li : définition, qualité JPEG, arrêt de lecture.
#[derive(Clone, Copy, Debug)]
pub struct ModeleWinUsb {
    pub pid: u16,
    pub nom: &'static str,
    pub largeur: u32,
    pub hauteur: u32,
    pub qualite: u8,
    pub limite: usize,
    pub arret_lecture: bool,
    pub images_seconde: u8,
}

pub const WINUSB: &[ModeleWinUsb] = &[
    ModeleWinUsb { pid: 0xA021, nom: "HydroShift II LCD Circle", largeur: 480, hauteur: 480, qualite: 85, limite: 153_600, arret_lecture: true, images_seconde: 30 },
    ModeleWinUsb { pid: 0xA034, nom: "HydroShift II LCD Square", largeur: 480, hauteur: 480, qualite: 85, limite: 153_600, arret_lecture: true, images_seconde: 30 },
    ModeleWinUsb { pid: 0xA068, nom: "HydroShift II OLED Curve", largeur: 1080, hauteur: 2288, qualite: 90, limite: 1_048_576, arret_lecture: true, images_seconde: 30 },
    ModeleWinUsb { pid: 0xA065, nom: "Lancool 207 Digital", largeur: 720, hauteur: 1472, qualite: 90, limite: 512_000, arret_lecture: true, images_seconde: 30 },
    ModeleWinUsb { pid: 0xA088, nom: "Universal Screen 8.8\"", largeur: 480, hauteur: 1920, qualite: 90, limite: 512_000, arret_lecture: true, images_seconde: 120 },
    ModeleWinUsb { pid: 0xA092, nom: "Vision 9.2\"", largeur: 464, hauteur: 1920, qualite: 90, limite: 512_000, arret_lecture: true, images_seconde: 120 },
    ModeleWinUsb { pid: 0xA018, nom: "TL Flex LCD", largeur: 400, hauteur: 400, qualite: 90, limite: 512_000, arret_lecture: false, images_seconde: 120 },
    ModeleWinUsb { pid: 0xA019, nom: "SL Infinity Flex LCD", largeur: 400, hauteur: 400, qualite: 90, limite: 512_000, arret_lecture: false, images_seconde: 120 },
];

pub fn modele_winusb(pid: u16) -> Option<&'static ModeleWinUsb> {
    WINUSB.iter().find(|m| m.pid == pid)
}

pub struct WinUsbLcd<L: Lien> {
    lien: L,
    entetes: Entetes,
    m: &'static ModeleWinUsb,
}

impl<L: Lien> WinUsbLcd<L> {
    fn echange(&mut self, paquet: &[u8]) -> Resultat<Vec<u8>> {
        self.lien.ecrire(paquet)?;
        self.lien.lire(512, 1000)
    }

    pub fn connecter(lien: L, m: &'static ModeleWinUsb) -> Resultat<Self> {
        let mut s = Self { lien, entetes: Entetes::default(), m };
        if m.arret_lecture {
            let p = s.entetes.winusb(CMD_ARRET_LECTURE, &[]);
            s.echange(&p)?;
        }
        let p = s.entetes.winusb(CMD_VERSION, &[]);
        let r = s.echange(&p)?;
        if r.len() > 8 {
            let fin = r[8..].iter().position(|&b| b == 0).map(|i| i + 8).unwrap_or(r.len());
            log::info!("Lian Li {} : micrologiciel {}", m.nom, String::from_utf8_lossy(&r[8..fin]).trim());
        }
        let p = s.entetes.winusb(CMD_IMAGES_SECONDE, &[m.images_seconde]);
        s.echange(&p)?;
        let p = s.entetes.horloge();
        s.echange(&p)?;
        let p = s.entetes.winusb(CMD_ARRET_HORLOGE, &[0]);
        s.echange(&p)?;
        // Calque PNG du dessus vidé (sinon il masque nos images)
        let png = png_transparent(m.largeur, m.hauteur);
        let mut p = s.entetes.winusb(CMD_PNG, &(png.len() as u32).to_be_bytes());
        p.extend_from_slice(&png);
        s.echange(&p)?;
        Ok(s)
    }
}

impl<L: Lien> Ecran for WinUsbLcd<L> {
    fn nom(&self) -> String {
        format!("Lian Li {} {}×{}", self.m.nom, self.m.largeur, self.m.hauteur)
    }
    fn canevas(&self, o: u32) -> (u32, u32) {
        canevas_pour(self.m.largeur, self.m.hauteur, o)
    }
    fn envoyer(&mut self, canevas: &Image, o: u32) -> Resultat<()> {
        let img = prepare(canevas, self.m.largeur, self.m.hauteur, o);
        let mut q = self.m.qualite;
        let mut j = jpeg(&img, q)?;
        while j.len() > self.m.limite && q > 40 {
            q -= 15;
            j = jpeg(&img, q)?;
        }
        let mut p = self.entetes.winusb(CMD_JPEG, &(j.len() as u32).to_be_bytes());
        p.extend_from_slice(&j);
        self.echange(&p)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Faux {
        ecrit: Vec<Vec<u8>>,
    }
    impl Lien for Faux {
        fn ecrire(&mut self, d: &[u8]) -> Resultat<()> {
            self.ecrit.push(d.to_vec());
            Ok(())
        }
        fn lire(&mut self, _t: usize, _d: u32) -> Resultat<Vec<u8>> {
            Ok(Vec::new())
        }
    }

    #[test]
    fn des_comme_la_reference() {
        // Bloc nul chiffré avec la clé « slv3tuzx » (IV = clé) : vérifié avec
        // l'implémentation de référence (DES-CBC, PKCS#7)
        // (vérifié avec « openssl enc -des-cbc -K 736c763374757a78 -iv 736c763374757a78 »)
        let c = des_cbc(&[0u8; 8]);
        assert_eq!(c, [0x6e, 0x4c, 0x1d, 0xf6, 0xaa, 0xb4, 0xfd, 0xe4, 0xa0, 0xe9, 0xfa, 0x2c, 0x38, 0x1b, 0xb5, 0xbb]);
        let mut e = Entetes::default();
        assert_eq!(e.classique(CMD_VERSION, &[]).len(), 512);
        let w = e.winusb(CMD_VERSION, &[]);
        assert_eq!(w.len(), 512);
        assert_eq!(&w[510..], &[0xA1, 0x1A]);
    }

    #[test]
    fn paquets_hid_tl_lcd() {
        let d: Vec<u8> = (0..1200u32).map(|i| i as u8).collect();
        let p = paquets_hid(2, 512, 0x46, &d);
        assert_eq!(p.len(), 3);
        assert_eq!(&p[0][..11], &[2, 0x46, 0, 0, 0x04, 0xB0, 0, 0, 0, 0x01, 0xF5]);
        assert_eq!(&p[2][6..11], &[0, 0, 2, 0, 198]);
        assert!(p.iter().all(|x| x.len() == 512));
    }

    #[test]
    fn ecrans_complets() {
        let img = Image::unie(320, 240, [10, 200, 90]);
        let mut tl = TlLcd::connecter(Faux { ecrit: Vec::new() }).unwrap();
        tl.envoyer(&img, 0).unwrap();
        let mut aio = AioHid::connecter(Faux { ecrit: Vec::new() }, "HydroShift LCD").unwrap();
        aio.envoyer(&img, 90).unwrap();
        assert!(aio.lien.ecrit.iter().all(|p| p.len() == 1024));
        let mut s = Slv3Lcd::connecter(Faux { ecrit: Vec::new() }).unwrap();
        s.envoyer(&img, 0).unwrap();
        assert_eq!(s.lien.ecrit.last().unwrap().len(), 102_400);
        for m in WINUSB {
            let mut w = WinUsbLcd::connecter(Faux { ecrit: Vec::new() }, m).unwrap();
            w.envoyer(&img, 0).unwrap();
            assert!(w.lien.ecrit.last().unwrap().len() > 512);
        }
    }

    #[test]
    fn png_valide() {
        let p = png_transparent(480, 1920);
        assert_eq!(&p[..8], b"\x89PNG\r\n\x1a\n");
        assert!(p.len() < 200_000);
    }

    #[test]
    fn date() {
        assert_eq!(date_utc(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(date_utc(1_798_329_600), (2026, 12, 27, 0, 0, 0));
    }
}
