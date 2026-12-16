//! Écrans connus : AIO, ventilateurs à écran et petits écrans de boîtier.
//!
//! Identifiants tirés de projets libres (thermalright-trcc-linux,
//! lian-li-linux, OpenLinkHub, turing-smart-screen-python, liquidctl). Le
//! 0416:5302 est testé sur du vrai matériel ; les autres sont « à l'essai ».

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protocole {
    /// HID « type 2 » : en-tête DA DB DC DD, RGB565, rapports de 512 octets.
    HidType2,
    /// HID « type 3 » (préfixe F5), trames fixes avec accusé de réception.
    HidType3,
    /// Écrans vus comme un disque USB (commandes SCSI F5).
    Scsi,
    /// USB bulk « ChiZhu » (en-tête 12 34 56 78, JPEG ou RGB565).
    Bulk,
    /// USB bulk « LY » (JPEG par paquets de 512 octets).
    Ly,
    /// Afficheurs à segments LED (série Digital), pas un écran LCD.
    LedHid,
    /// NZXT Kraken Z / 2023 / 2024 (HID + bulk).
    NzxtKraken,
    /// Lian Li UNI FAN TL LCD (HID, rapports de 512 octets).
    LianLiTl,
    /// Lian Li HydroShift / Galahad II LCD (HID, rapports de 1024 octets).
    LianLiAio,
    /// Lian Li SL V3 / TL V2 LCD (USB bulk, en-têtes chiffrés).
    LianLiSlv3,
    /// Lian Li WinUSB : HydroShift II, Universal Screen, Vision, Flex…
    LianLiWinUsb,
    /// Corsair Elite LCD / XC7 / Nautilus LCD (HID, JPEG).
    CorsairLcd,
    /// Écrans USB-C série Turing / UsbMonitor / XuanFang.
    Turing,
}

/// Grandes familles, pour ranger la liste des écrans compatibles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Categorie {
    /// Watercooling AIO (écran sur la pompe) et waterblocks.
    Aio,
    /// Ventilateurs avec un petit écran au centre.
    Ventilateur,
    /// Écrans indépendants (boîtier, petit écran USB).
    Ecran,
}

impl Categorie {
    pub fn nom(self) -> &'static str {
        match self {
            Categorie::Aio => "Watercooling (AIO)",
            Categorie::Ventilateur => "Ventilateurs à écran",
            Categorie::Ecran => "Écrans de boîtier et USB",
        }
    }
}

impl ModeleConnu {
    pub fn categorie(&self) -> Categorie {
        match self.protocole {
            Protocole::LianLiTl | Protocole::LianLiSlv3 => Categorie::Ventilateur,
            Protocole::LianLiWinUsb if matches!(self.pid, 0xA018 | 0xA019) => Categorie::Ventilateur,
            Protocole::LianLiWinUsb if matches!(self.pid, 0xA065 | 0xA088 | 0xA092) => Categorie::Ecran,
            Protocole::Turing => Categorie::Ecran,
            Protocole::Ly => Categorie::Ecran,
            _ => Categorie::Aio,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Statut {
    /// Implémenté et validé sur un vrai écran.
    Teste,
    /// Implémenté d'après la documentation, sans test matériel.
    Experimental,
    /// Connu, pas encore implémenté.
    Prevu,
}

#[derive(Clone, Copy, Debug)]
pub struct ModeleConnu {
    pub vid: u16,
    pub pid: u16,
    pub marque: &'static str,
    pub nom: &'static str,
    /// Définition annoncée (« 320×240 », « selon le modèle »…).
    pub definition: &'static str,
    pub protocole: Protocole,
    pub statut: Statut,
    /// Projet libre qui documente le protocole.
    pub source: &'static str,
}

const TRCC: &str = "thermalright-trcc-linux (GPL-3)";
const REJEB: &str = "thermalright-lcd-control (Apache-2.0)";
const LIANLI: &str = "lian-li-linux (MIT)";
const OLH: &str = "OpenLinkHub (GPL-3)";
const TURING: &str = "turing-smart-screen-python (GPL-3)";

/// Sources : thermalright-trcc-linux, thermalright-lcd-control, liquidctl,
/// lian-li-linux. Seul le 0416:5302 est validé sur du vrai matériel.
pub const MODELES: &[ModeleConnu] = &[
    // --- Thermalright ---
    ModeleConnu { vid: 0x0416, pid: 0x5302, marque: "Thermalright",
                  nom: "Frozen Warframe, Trofeo Vision, Assassin Spirit 120 Vision, BA120 Vision, Elite Vision",
                  definition: "320×240 testé ; 240×240 à 1920×462 selon le PM", protocole: Protocole::HidType2, statut: Statut::Teste, source: TRCC },
    ModeleConnu { vid: 0x0418, pid: 0x5303, marque: "Thermalright", nom: "TARAN ARMS",
                  definition: "320×320", protocole: Protocole::HidType3, statut: Statut::Experimental, source: TRCC },
    ModeleConnu { vid: 0x0418, pid: 0x5304, marque: "Thermalright", nom: "TARAN ARMS",
                  definition: "320×320 / 480×480", protocole: Protocole::HidType3, statut: Statut::Experimental, source: TRCC },
    ModeleConnu { vid: 0x0416, pid: 0x5406, marque: "Thermalright", nom: "LC1, LC2, LC3, LC5, Elite Vision 360",
                  definition: "320×320", protocole: Protocole::HidType3, statut: Statut::Experimental, source: TRCC },
    ModeleConnu { vid: 0x0402, pid: 0x3922, marque: "Thermalright", nom: "Frozen Warframe 360 / SE / Ultra (SCSI)",
                  definition: "320×320", protocole: Protocole::Scsi, statut: Statut::Experimental, source: REJEB },
    ModeleConnu { vid: 0x87CD, pid: 0x70DB, marque: "Thermalright",
                  nom: "Frozen Horizon Pro, Frozen Magic Pro, Frozen Vision V2, Core Vision, Wonder Vision",
                  definition: "selon le modèle", protocole: Protocole::Scsi, statut: Statut::Experimental, source: TRCC },
    ModeleConnu { vid: 0x87AD, pid: 0x70DB, marque: "Thermalright",
                  nom: "GrandVision 360, Mjolnir Vision 360, Wonder Vision Pro, Frozen Warframe Pro, Phantom Spirit Vision EVO",
                  definition: "480×480 et plus", protocole: Protocole::Bulk, statut: Statut::Experimental, source: REJEB },
    ModeleConnu { vid: 0x0416, pid: 0x5408, marque: "Thermalright", nom: "Trofeo Vision 9.16",
                  definition: "1920×462 / 1280×480", protocole: Protocole::Ly, statut: Statut::Experimental, source: REJEB },
    ModeleConnu { vid: 0x0416, pid: 0x5409, marque: "Thermalright", nom: "Trofeo Vision 9.16 (LY1)",
                  definition: "selon le modèle", protocole: Protocole::Ly, statut: Statut::Experimental, source: REJEB },
    ModeleConnu { vid: 0x0416, pid: 0x8001, marque: "Thermalright",
                  nom: "Série Digital (AX120, PA120, Phantom Spirit Digital…) : afficheur à segments",
                  definition: "segments LED", protocole: Protocole::LedHid, statut: Statut::Prevu, source: TRCC },
    // --- NZXT ---
    ModeleConnu { vid: 0x1E71, pid: 0x3008, marque: "NZXT", nom: "Kraken Z53, Z63, Z73",
                  definition: "320×320", protocole: Protocole::NzxtKraken, statut: Statut::Prevu, source: "liquidctl (GPL-3)" },
    ModeleConnu { vid: 0x1E71, pid: 0x300C, marque: "NZXT", nom: "Kraken 2023 Elite",
                  definition: "640×640", protocole: Protocole::NzxtKraken, statut: Statut::Prevu, source: "liquidctl (GPL-3)" },
    ModeleConnu { vid: 0x1E71, pid: 0x300E, marque: "NZXT", nom: "Kraken 2023",
                  definition: "240×240", protocole: Protocole::NzxtKraken, statut: Statut::Prevu, source: "liquidctl (GPL-3)" },
    ModeleConnu { vid: 0x1E71, pid: 0x3012, marque: "NZXT", nom: "Kraken 2024 Elite RGB",
                  definition: "640×640", protocole: Protocole::NzxtKraken, statut: Statut::Prevu, source: "liquidctl (GPL-3)" },
    ModeleConnu { vid: 0x1E71, pid: 0x3014, marque: "NZXT", nom: "Kraken 2024 Plus",
                  definition: "240×240", protocole: Protocole::NzxtKraken, statut: Statut::Prevu, source: "liquidctl (GPL-3)" },
    // --- Lian Li : AIO ---
    ModeleConnu { vid: 0x0416, pid: 0x7398, marque: "Lian Li", nom: "HydroShift LCD",
                  definition: "480×480", protocole: Protocole::LianLiAio, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x0416, pid: 0x7399, marque: "Lian Li", nom: "HydroShift LCD",
                  definition: "480×480", protocole: Protocole::LianLiAio, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x0416, pid: 0x739A, marque: "Lian Li", nom: "HydroShift LCD",
                  definition: "480×480", protocole: Protocole::LianLiAio, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x0416, pid: 0x7391, marque: "Lian Li", nom: "Galahad II LCD",
                  definition: "480×480", protocole: Protocole::LianLiAio, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x0416, pid: 0x7395, marque: "Lian Li", nom: "Galahad II Vision",
                  definition: "480×480", protocole: Protocole::LianLiAio, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA021, marque: "Lian Li", nom: "HydroShift II LCD Circle",
                  definition: "480×480", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA034, marque: "Lian Li", nom: "HydroShift II LCD Square",
                  definition: "480×480", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA068, marque: "Lian Li", nom: "HydroShift II OLED Curve",
                  definition: "1080×2288", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    // --- Lian Li : ventilateurs à écran ---
    ModeleConnu { vid: 0x04FC, pid: 0x7393, marque: "Lian Li", nom: "UNI FAN TL LCD",
                  definition: "400×400", protocole: Protocole::LianLiTl, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0x0005, marque: "Lian Li", nom: "UNI FAN SL V3 LCD (sans fil, écran en USB)",
                  definition: "400×400", protocole: Protocole::LianLiSlv3, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0x0006, marque: "Lian Li", nom: "UNI FAN TL V2 LCD (sans fil, écran en USB)",
                  definition: "400×400", protocole: Protocole::LianLiSlv3, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA018, marque: "Lian Li", nom: "UNI FAN TL Flex LCD",
                  definition: "400×400", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA019, marque: "Lian Li", nom: "UNI FAN SL Infinity Flex LCD",
                  definition: "400×400", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    // --- Lian Li : écrans de boîtier ---
    ModeleConnu { vid: 0x1CBE, pid: 0xA088, marque: "Lian Li", nom: "Universal Screen 8.8\"",
                  definition: "480×1920", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA092, marque: "Lian Li", nom: "Vision 9.2\"",
                  definition: "464×1920", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    ModeleConnu { vid: 0x1CBE, pid: 0xA065, marque: "Lian Li", nom: "Lancool 207 Digital",
                  definition: "720×1472", protocole: Protocole::LianLiWinUsb, statut: Statut::Experimental, source: LIANLI },
    // --- Corsair ---
    ModeleConnu { vid: 0x1B1C, pid: 0x0C39, marque: "Corsair", nom: "iCUE Elite LCD (capuchon de pompe)",
                  definition: "480×480", protocole: Protocole::CorsairLcd, statut: Statut::Experimental, source: OLH },
    ModeleConnu { vid: 0x1B1C, pid: 0x0C33, marque: "Corsair", nom: "iCUE Elite LCD (capuchon de pompe)",
                  definition: "480×480", protocole: Protocole::CorsairLcd, statut: Statut::Experimental, source: OLH },
    ModeleConnu { vid: 0x1B1C, pid: 0x0C42, marque: "Corsair", nom: "XC7 Elite LCD (waterblock)",
                  definition: "480×480", protocole: Protocole::CorsairLcd, statut: Statut::Experimental, source: OLH },
    ModeleConnu { vid: 0x1B1C, pid: 0x0C45, marque: "Corsair", nom: "Nautilus LCD",
                  definition: "480×480", protocole: Protocole::CorsairLcd, statut: Statut::Experimental, source: OLH },
    ModeleConnu { vid: 0x1B1C, pid: 0x0C47, marque: "Corsair", nom: "Nautilus LCD",
                  definition: "480×480", protocole: Protocole::CorsairLcd, statut: Statut::Experimental, source: OLH },
    // --- Petits écrans USB-C ---
    ModeleConnu { vid: 0x1A86, pid: 0x5722, marque: "Turing / XuanFang", nom: "Smart Screen 3,5\", UsbMonitor 3,5\" / 5\" / 7\"",
                  definition: "320×480 à 600×1024", protocole: Protocole::Turing, statut: Statut::Experimental, source: TURING },
];

pub fn chercher(vid: u16, pid: u16) -> Option<&'static ModeleConnu> {
    MODELES.iter().find(|m| m.vid == vid && m.pid == pid)
}
