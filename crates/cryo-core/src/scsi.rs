//! Écrans Thermalright vus par Windows comme un disque USB : on leur parle en
//! commandes SCSI « fabricant » (SCSI_PASS_THROUGH_DIRECT). Il faut les droits
//! administrateur pour ouvrir le disque.
//!
//! Méthode reprise de thermalright-trcc-linux (GPL-3.0-or-later,
//! `adapters/system/_windows_drives.py` et `windows.py`) : on cherche parmi
//! les disques celui dont un parent est `USB\VID_xxxx&PID_yyyy`.

use crate::erreur::{Erreur, Resultat};
use crate::registre::{self, ModeleConnu, Protocole};
use crate::thermalright::LienScsi;

use windows_sys::core::GUID;
use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Get_Device_IDW, CM_Get_Parent, SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInterfaces,
    SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT,
    SP_DEVICE_INTERFACE_DATA, SP_DEVINFO_DATA,
};
use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
use windows_sys::Win32::System::IO::DeviceIoControl;

const DISQUES: GUID = GUID {
    data1: 0x53f5_6307, data2: 0xb6bf, data3: 0x11d0,
    data4: [0x94, 0xf2, 0x00, 0xa0, 0xc9, 0x1e, 0xfb, 0x8b],
};
const IOCTL_SCSI_PASS_THROUGH_DIRECT: u32 = 0x4D014;

#[repr(C)]
struct ScsiPassThroughDirect {
    length: u16,
    scsi_status: u8,
    path_id: u8,
    target_id: u8,
    lun: u8,
    cdb_length: u8,
    sense_info_length: u8,
    data_in: u8,
    data_transfer_length: u32,
    timeout: u32,
    data_buffer: *mut core::ffi::c_void,
    sense_info_offset: u32,
    cdb: [u8; 16],
}

#[repr(C)]
struct AvecSens {
    sptd: ScsiPassThroughDirect,
    _bourrage: u32,
    sens: [u8; 32],
}

fn identifiant(noeud: u32) -> String {
    let mut buf = [0u16; 512];
    if unsafe { CM_Get_Device_IDW(noeud, buf.as_mut_ptr(), buf.len() as u32, 0) } != 0 {
        return String::new();
    }
    let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

/// VID/PID USB d'un disque, en remontant ses parents.
fn usb_du_disque(noeud: u32) -> Option<(u16, u16)> {
    let mut n = noeud;
    for _ in 0..10 {
        let id = identifiant(n).to_uppercase();
        if let Some(reste) = id.strip_prefix("USB\\VID_") {
            let vid = u16::from_str_radix(reste.get(..4)?, 16).ok()?;
            let pid = u16::from_str_radix(reste.get(9..13)?, 16).ok()?;
            return Some((vid, pid));
        }
        let mut parent = 0u32;
        if unsafe { CM_Get_Parent(&mut parent, n, 0) } != 0 {
            return None;
        }
        n = parent;
    }
    None
}

/// Chemins des interfaces disque, avec leur VID/PID USB s'il y en a un.
fn disques() -> Vec<(Vec<u16>, Option<(u16, u16)>)> {
    let mut v = Vec::new();
    unsafe {
        let info = SetupDiGetClassDevsW(&DISQUES, std::ptr::null(), std::ptr::null_mut(), DIGCF_PRESENT | DIGCF_DEVICEINTERFACE);
        if info == -1 || info == 0 {
            return v;
        }
        let mut i = 0;
        loop {
            let mut itf: SP_DEVICE_INTERFACE_DATA = std::mem::zeroed();
            itf.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if SetupDiEnumDeviceInterfaces(info, std::ptr::null(), &DISQUES, i, &mut itf) == 0 {
                break;
            }
            i += 1;
            let mut requis = 0u32;
            SetupDiGetDeviceInterfaceDetailW(info, &itf, std::ptr::null_mut(), 0, &mut requis, std::ptr::null_mut());
            if requis == 0 {
                continue;
            }
            // SP_DEVICE_INTERFACE_DETAIL_DATA_W : cbSize (8 en 64 bits) puis le chemin
            let mut tampon = vec![0u64; (requis as usize + 7) / 8 + 1];
            let detail = tampon.as_mut_ptr() as *mut u8;
            *(detail as *mut u32) = if cfg!(target_pointer_width = "64") { 8 } else { 6 };
            let mut dev: SP_DEVINFO_DATA = std::mem::zeroed();
            dev.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiGetDeviceInterfaceDetailW(info, &itf, detail as _, requis, std::ptr::null_mut(), &mut dev) == 0 {
                continue;
            }
            let chemin = detail.add(4) as *const u16;
            let mut n = 0;
            while *chemin.add(n) != 0 {
                n += 1;
            }
            let mut c: Vec<u16> = std::slice::from_raw_parts(chemin, n).to_vec();
            c.push(0);
            v.push((c, usb_du_disque(dev.DevInst)));
        }
        SetupDiDestroyDeviceInfoList(info);
    }
    v
}

/// Écrans SCSI connus actuellement branchés.
pub fn detecter() -> Vec<&'static ModeleConnu> {
    disques()
        .into_iter()
        .filter_map(|(_, usb)| usb)
        .filter_map(|(vid, pid)| registre::chercher(vid, pid))
        .filter(|m| m.protocole == Protocole::Scsi)
        .collect()
}

pub struct LienScsiWin {
    h: HANDLE,
}

// Le handle n'est utilisé que par le fil d'affichage.
unsafe impl Send for LienScsiWin {}

impl LienScsiWin {
    pub fn ouvrir(vid: u16, pid: u16) -> Resultat<Self> {
        let (chemin, _) = disques()
            .into_iter()
            .find(|(_, usb)| *usb == Some((vid, pid)))
            .ok_or(Erreur::EcranIntrouvable)?;
        let h = unsafe {
            CreateFileW(chemin.as_ptr(), GENERIC_READ | GENERIC_WRITE, FILE_SHARE_READ | FILE_SHARE_WRITE,
                        std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut())
        };
        if h == INVALID_HANDLE_VALUE {
            return Err(Erreur::Ouverture("disque de l'écran inaccessible (lance Cryo en administrateur)".into()));
        }
        Ok(Self { h })
    }

    fn commande(&mut self, cdb: &[u8; 16], donnees: &mut [u8], lecture: bool) -> Resultat<()> {
        let mut s: AvecSens = unsafe { std::mem::zeroed() };
        s.sptd.length = std::mem::size_of::<ScsiPassThroughDirect>() as u16;
        s.sptd.cdb_length = 16;
        s.sptd.sense_info_length = 32;
        s.sptd.data_in = if lecture { 1 } else { 0 };
        s.sptd.data_transfer_length = donnees.len() as u32;
        s.sptd.timeout = 10;
        s.sptd.data_buffer = donnees.as_mut_ptr() as _;
        s.sptd.sense_info_offset = std::mem::offset_of!(AvecSens, sens) as u32;
        s.sptd.cdb = *cdb;
        let mut rendu = 0u32;
        let taille = std::mem::size_of::<AvecSens>() as u32;
        let ok = unsafe {
            DeviceIoControl(self.h, IOCTL_SCSI_PASS_THROUGH_DIRECT, &s as *const _ as _, taille,
                            &mut s as *mut _ as _, taille, &mut rendu, std::ptr::null_mut())
        };
        if ok == 0 {
            return Err(Erreur::Envoi(format!("SCSI : {}", std::io::Error::last_os_error())));
        }
        Ok(())
    }
}

impl LienScsi for LienScsiWin {
    fn lire(&mut self, cdb: &[u8; 16], taille: usize) -> Resultat<Vec<u8>> {
        let mut buf = vec![0u8; taille];
        self.commande(cdb, &mut buf, true)?;
        Ok(buf)
    }
    fn ecrire(&mut self, cdb: &[u8; 16], donnees: &[u8]) -> Resultat<()> {
        let mut buf = donnees.to_vec();
        self.commande(cdb, &mut buf, false)
    }
}

impl Drop for LienScsiWin {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.h) };
    }
}
