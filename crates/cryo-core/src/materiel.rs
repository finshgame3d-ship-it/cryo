//! Accès réel aux écrans : liens HID (hidapi), USB bulk (libusb) et SCSI
//! (Windows), détection de ce qui est branché et ouverture du bon protocole.

use std::time::Duration;

use crate::ecrans::{Ecran, Lien};
use crate::erreur::{Erreur, Resultat};
use crate::registre::{self, ModeleConnu, Protocole, Statut};
use crate::thermalright::{BulkLcd, HidLcd, LyLcd};

// ---------------------------------------------------------------- HID

/// Lien HID : écrit par rapports de taille fixe (512 octets d'habitude ;
/// la taille est trouvée au premier envoi si le pilote en veut une autre).
pub struct LienHid {
    dev: hidapi::HidDevice,
    taille: usize,
    _api: hidapi::HidApi,
}

impl LienHid {
    pub fn ouvrir(chemin: &str) -> Resultat<Self> {
        let api = hidapi::HidApi::new().map_err(|e| Erreur::Ouverture(e.to_string()))?;
        let c = std::ffi::CString::new(chemin).map_err(|e| Erreur::Ouverture(e.to_string()))?;
        let dev = api.open_path(&c).map_err(|e| Erreur::Ouverture(e.to_string()))?;
        dev.set_blocking_mode(true).map_err(|e| Erreur::Ouverture(e.to_string()))?;
        Ok(Self { dev, taille: 512, _api: api })
    }

    fn envoyer_rapport(&self, bloc: &[u8], taille: usize) -> Result<(), String> {
        let mut buf = vec![0u8; taille + 1]; // octet 0 = ID de rapport
        buf[1..1 + bloc.len()].copy_from_slice(bloc);
        let n = self.dev.write(&buf).map_err(|e| e.to_string())?;
        if n < taille { Err(format!("écriture incomplète ({n}/{})", buf.len())) } else { Ok(()) }
    }
}

impl Lien for LienHid {
    fn ecrire(&mut self, donnees: &[u8]) -> Resultat<()> {
        let mut blocs = donnees.chunks(self.taille);
        if let Some(premier) = blocs.next() {
            if let Err(e) = self.envoyer_rapport(premier, self.taille) {
                // Autre taille de rapport ? On essaie les tailles courantes.
                let mut trouve = false;
                for t in [1024, 64, 2048, 4096] {
                    if t != self.taille && self.envoyer_rapport(&donnees[..t.min(donnees.len())], t).is_ok() {
                        log::info!("rapports HID de {t} octets");
                        self.taille = t;
                        trouve = true;
                        break;
                    }
                }
                if !trouve {
                    return Err(Erreur::Envoi(e));
                }
                // Reprendre avec la bonne taille, après le premier bloc envoyé
                for bloc in donnees[self.taille.min(donnees.len())..].chunks(self.taille) {
                    self.envoyer_rapport(bloc, self.taille).map_err(Erreur::Envoi)?;
                }
                return Ok(());
            }
        }
        for bloc in blocs {
            self.envoyer_rapport(bloc, self.taille).map_err(Erreur::Envoi)?;
        }
        Ok(())
    }

    fn lire(&mut self, taille: usize, delai_ms: u32) -> Resultat<Vec<u8>> {
        let mut buf = vec![0u8; taille.max(64) + 1];
        let n = self.dev.read_timeout(&mut buf, delai_ms as i32).map_err(|e| Erreur::Envoi(e.to_string()))?;
        buf.truncate(n);
        Ok(buf)
    }
}

/// Lien HID « brut » : chaque écriture est un rapport complet, octet 0 =
/// identifiant de rapport (Lian Li, Corsair).
pub struct LienHidBrut {
    dev: hidapi::HidDevice,
    _api: hidapi::HidApi,
}

impl LienHidBrut {
    pub fn ouvrir(chemin: &str) -> Resultat<Self> {
        let api = hidapi::HidApi::new().map_err(|e| Erreur::Ouverture(e.to_string()))?;
        let c = std::ffi::CString::new(chemin).map_err(|e| Erreur::Ouverture(e.to_string()))?;
        let dev = api.open_path(&c).map_err(|e| Erreur::Ouverture(e.to_string()))?;
        dev.set_blocking_mode(true).map_err(|e| Erreur::Ouverture(e.to_string()))?;
        Ok(Self { dev, _api: api })
    }
}

impl Lien for LienHidBrut {
    fn ecrire(&mut self, donnees: &[u8]) -> Resultat<()> {
        self.dev.write(donnees).map_err(|e| Erreur::Envoi(e.to_string()))?;
        Ok(())
    }

    fn lire(&mut self, taille: usize, delai_ms: u32) -> Resultat<Vec<u8>> {
        let mut buf = vec![0u8; taille.max(64)];
        let n = self.dev.read_timeout(&mut buf, delai_ms as i32).map_err(|e| Erreur::Envoi(e.to_string()))?;
        buf.truncate(n);
        Ok(buf)
    }
}

// ---------------------------------------------------------------- série

/// Port série USB (écrans Turing / XuanFang).
pub struct LienSerie {
    port: Box<dyn serialport::SerialPort>,
}

impl LienSerie {
    pub fn ouvrir(nom: &str) -> Resultat<Self> {
        let port = serialport::new(nom, 115_200)
            .timeout(Duration::from_secs(2))
            .open()
            .map_err(|e| Erreur::Ouverture(format!("{nom} : {e}")))?;
        let _ = port.clear(serialport::ClearBuffer::All);
        Ok(Self { port })
    }
}

impl Lien for LienSerie {
    fn ecrire(&mut self, donnees: &[u8]) -> Resultat<()> {
        use std::io::Write;
        self.port.write_all(donnees).map_err(|e| Erreur::Envoi(e.to_string()))
    }

    fn lire(&mut self, taille: usize, delai_ms: u32) -> Resultat<Vec<u8>> {
        use std::io::Read;
        let _ = self.port.set_timeout(Duration::from_millis(delai_ms as u64));
        let mut buf = vec![0u8; taille];
        let mut n = 0;
        while n < taille {
            match self.port.read(&mut buf[n..]) {
                Ok(0) => break,
                Ok(k) => n += k,
                Err(e) if e.kind() == std::io::ErrorKind::TimedOut => break,
                Err(e) => return Err(Erreur::Envoi(e.to_string())),
            }
        }
        let _ = self.port.set_timeout(Duration::from_secs(2));
        buf.truncate(n);
        Ok(buf)
    }
}

/// Ports série des écrans Turing : (nom du port, révision).
fn ports_turing() -> Vec<(String, crate::turing::Revision)> {
    let Ok(ports) = serialport::available_ports() else { return Vec::new() };
    ports.into_iter().filter_map(|p| match p.port_type {
        serialport::SerialPortType::UsbPort(u) if u.vid == 0x1A86 && u.pid == 0x5722 => {
            // XuanFang : numéro de série « 2017-2-25 »
            let rev = if u.serial_number.as_deref() == Some("2017-2-25") { crate::turing::Revision::B } else { crate::turing::Revision::A };
            Some((p.port_name, rev))
        }
        _ => None,
    }).collect()
}

// ---------------------------------------------------------------- USB bulk

/// Lien USB bulk (libusb). Sous Windows, l'écran doit utiliser le pilote
/// WinUSB (installé par TRCC, ou avec Zadig).
pub struct LienBulk {
    h: rusb::DeviceHandle<rusb::GlobalContext>,
    sortie: u8,
    entree: u8,
    /// Paquet vide après une trame multiple de 512 octets (Thermalright).
    zlp: bool,
}

impl LienBulk {
    pub fn ouvrir(vid: u16, pid: u16) -> Resultat<Self> {
        let h = rusb::open_device_with_vid_pid(vid, pid)
            .ok_or_else(|| Erreur::Ouverture(format!("{vid:04x}:{pid:04x} : pas d'accès USB (pilote WinUSB ?)")))?;
        let _ = h.set_auto_detach_kernel_driver(true);
        let (mut sortie, mut entree) = (0x01, 0x81);
        if let Ok(conf) = h.device().active_config_descriptor() {
            for itf in conf.interfaces() {
                for d in itf.descriptors() {
                    for ep in d.endpoint_descriptors() {
                        if ep.transfer_type() == rusb::TransferType::Bulk {
                            match ep.direction() {
                                rusb::Direction::Out => sortie = ep.address(),
                                rusb::Direction::In => entree = ep.address(),
                            }
                        }
                    }
                }
            }
        }
        h.claim_interface(0).map_err(|e| Erreur::Ouverture(format!("interface USB : {e}")))?;
        Ok(Self { h, sortie, entree, zlp: true })
    }

    /// Sans paquet vide final (Lian Li).
    pub fn sans_zlp(mut self) -> Self {
        self.zlp = false;
        self
    }
}

impl Lien for LienBulk {
    fn ecrire(&mut self, donnees: &[u8]) -> Resultat<()> {
        for bloc in donnees.chunks(16 * 1024) {
            self.h.write_bulk(self.sortie, bloc, Duration::from_secs(5)).map_err(|e| Erreur::Envoi(e.to_string()))?;
        }
        // Paquet vide si la trame tombe pile sur 512 octets
        if self.zlp && !donnees.is_empty() && donnees.len() % 512 == 0 {
            let _ = self.h.write_bulk(self.sortie, &[], Duration::from_secs(5));
        }
        Ok(())
    }

    fn lire(&mut self, taille: usize, delai_ms: u32) -> Resultat<Vec<u8>> {
        let mut buf = vec![0u8; taille];
        match self.h.read_bulk(self.entree, &mut buf, Duration::from_millis(delai_ms as u64)) {
            Ok(n) => {
                buf.truncate(n);
                Ok(buf)
            }
            Err(rusb::Error::Timeout) => Ok(Vec::new()),
            Err(e) => Err(Erreur::Envoi(e.to_string())),
        }
    }
}

// ---------------------------------------------------------------- détection

/// Un écran connu, branché.
#[derive(Clone, Debug)]
pub struct Detecte {
    pub modele: &'static ModeleConnu,
    /// Chemin HID, ou nom du port série (vide pour les autres liens).
    pub chemin: String,
    /// Révision des écrans série Turing.
    pub turing: Option<crate::turing::Revision>,
}

/// Les écrans connus actuellement branchés (sans les ouvrir).
pub fn detecter() -> Vec<Detecte> {
    let mut v = Vec::new();
    if let Ok(api) = hidapi::HidApi::new() {
        // Une seule interface par écran : la 0, page d'usage fabricant de préférence
        let mut vus: Vec<(u16, u16)> = Vec::new();
        let mut liste: Vec<_> = api.device_list().collect();
        liste.sort_by_key(|d| (d.interface_number() != 0, d.usage_page() < 0xFF00));
        for d in liste {
            let (vid, pid) = (d.vendor_id(), d.product_id());
            if let Some(m) = registre::chercher(vid, pid) {
                let hid = matches!(m.protocole, Protocole::HidType2 | Protocole::HidType3 | Protocole::LianLiTl | Protocole::LianLiAio | Protocole::CorsairLcd);
                if hid && !vus.contains(&(vid, pid)) {
                    vus.push((vid, pid));
                    v.push(Detecte { modele: m, chemin: d.path().to_string_lossy().into_owned(), turing: None });
                }
            }
        }
    }
    if let Ok(liste) = rusb::devices() {
        for d in liste.iter() {
            if let Ok(desc) = d.device_descriptor() {
                if let Some(m) = registre::chercher(desc.vendor_id(), desc.product_id()) {
                    if matches!(m.protocole, Protocole::Bulk | Protocole::Ly | Protocole::LianLiSlv3 | Protocole::LianLiWinUsb)
                        && !v.iter().any(|x| std::ptr::eq(x.modele, m)) {
                        v.push(Detecte { modele: m, chemin: String::new(), turing: None });
                    }
                }
            }
        }
    }
    if let Some(m) = registre::chercher(0x1A86, 0x5722) {
        for (port, rev) in ports_turing() {
            v.push(Detecte { modele: m, chemin: port, turing: Some(rev) });
        }
    }
    #[cfg(windows)]
    for m in crate::scsi::detecter() {
        v.push(Detecte { modele: m, chemin: String::new(), turing: None });
    }
    v
}

/// Ouvre un écran détecté avec le protocole de sa famille.
pub fn ouvrir(d: &Detecte, zero_fin_ligne: bool) -> Resultat<Box<dyn Ecran>> {
    let m = d.modele;
    Ok(match m.protocole {
        Protocole::HidType2 | Protocole::HidType3 => {
            let type_ = if m.protocole == Protocole::HidType2 { 2 } else { 3 };
            let mut e = HidLcd::connecter(LienHid::ouvrir(&d.chemin)?, type_)?;
            e.zero_fin_ligne = zero_fin_ligne;
            Box::new(e)
        }
        Protocole::Bulk => Box::new(BulkLcd::connecter(LienBulk::ouvrir(m.vid, m.pid)?)?),
        Protocole::Ly => Box::new(LyLcd::connecter(LienBulk::ouvrir(m.vid, m.pid)?, m.pid)?),
        Protocole::LianLiTl => Box::new(crate::lianli::TlLcd::connecter(LienHidBrut::ouvrir(&d.chemin)?)?),
        Protocole::LianLiAio => Box::new(crate::lianli::AioHid::connecter(LienHidBrut::ouvrir(&d.chemin)?, m.nom)?),
        Protocole::LianLiSlv3 => Box::new(crate::lianli::Slv3Lcd::connecter(LienBulk::ouvrir(m.vid, m.pid)?.sans_zlp())?),
        Protocole::LianLiWinUsb => {
            let mw = crate::lianli::modele_winusb(m.pid).ok_or_else(|| Erreur::NonPrisEnCharge(m.nom.into()))?;
            Box::new(crate::lianli::WinUsbLcd::connecter(LienBulk::ouvrir(m.vid, m.pid)?.sans_zlp(), mw)?)
        }
        Protocole::CorsairLcd => Box::new(crate::corsair::CorsairLcd::connecter(LienHidBrut::ouvrir(&d.chemin)?, m.nom)?),
        Protocole::Turing => Box::new(crate::turing::Turing::connecter(
            LienSerie::ouvrir(&d.chemin)?,
            d.turing.unwrap_or(crate::turing::Revision::A),
        )?),
        #[cfg(windows)]
        Protocole::Scsi => Box::new(crate::thermalright::ScsiLcd::connecter(crate::scsi::LienScsiWin::ouvrir(m.vid, m.pid)?)?),
        _ => return Err(Erreur::NonPrisEnCharge(format!("{} {}", m.marque, m.nom))),
    })
}

/// Ouvre le premier écran qui répond (les testés d'abord), avec plusieurs
/// essais : certains firmwares redémarrent sur la poignée de main.
pub fn ouvrir_premier(zero_fin_ligne: bool, essais: u32) -> Resultat<Box<dyn Ecran>> {
    let mut derniere = Erreur::EcranIntrouvable;
    for essai in 1..=essais.max(1) {
        let mut liste = detecter();
        liste.sort_by_key(|d| d.modele.statut != Statut::Teste);
        if liste.is_empty() {
            derniere = Erreur::EcranIntrouvable;
        }
        for d in &liste {
            match ouvrir(d, zero_fin_ligne) {
                Ok(e) => {
                    log::info!("écran ouvert : {}", e.nom());
                    return Ok(e);
                }
                Err(e) => {
                    log::warn!("{} {} : {e}", d.modele.marque, d.modele.nom);
                    derniere = e;
                }
            }
        }
        if essai < essais {
            std::thread::sleep(Duration::from_secs(1));
        }
    }
    Err(derniere)
}
