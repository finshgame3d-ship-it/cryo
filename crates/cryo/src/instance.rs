//! Une seule instance de Cryo à la fois (deux programmes sur l'écran = image
//! cassée). Relancer Cryo alors qu'il tourne déjà ne fait que réveiller la
//! fenêtre de l'instance en cours.

#[cfg(windows)]
mod imp {
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
    use windows_sys::Win32::Security::Authorization::{ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1};
    use windows_sys::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
    use windows_sys::Win32::System::Threading::{CreateEventW, CreateMutexW, OpenEventW, SetEvent, WaitForSingleObject, EVENT_MODIFY_STATE, INFINITE};

    const VERROU: &str = "Local\\CryoEcranThermalright";
    const REVEIL: &str = "Local\\CryoOuvrirFenetre";

    fn large(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    /// Accès pour tout le monde, niveau d'intégrité bas : une instance lancée
    /// sans droits peut détecter et réveiller une instance administrateur.
    fn securite() -> Option<SECURITY_ATTRIBUTES> {
        let sddl = large("D:(A;;GA;;;WD)S:(ML;;NW;;;LW)");
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // Le descripteur n'est jamais libéré : il sert toute la vie du processus.
        let ok = unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), SDDL_REVISION_1, &mut sd, std::ptr::null_mut())
        };
        (ok != 0).then(|| SECURITY_ATTRIBUTES {
            nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        })
    }

    fn attributs(sa: &Option<SECURITY_ATTRIBUTES>) -> *const SECURITY_ATTRIBUTES {
        sa.as_ref().map(|s| s as *const _).unwrap_or(std::ptr::null())
    }

    pub fn verrouiller(attendre: bool) -> bool {
        let nom = large(VERROU);
        let sa = securite();
        let fin = Instant::now() + Duration::from_secs(if attendre { 15 } else { 0 });
        loop {
            // La poignée reste ouverte jusqu'à la fin du processus (volontairement).
            let h = unsafe { CreateMutexW(attributs(&sa), 0, nom.as_ptr()) };
            let existe = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
            if !h.is_null() && !existe {
                return true;
            }
            // h nul = accès refusé : le verrou existe, créé par une instance administrateur
            if !h.is_null() {
                unsafe { CloseHandle(h) };
            }
            if Instant::now() >= fin {
                return false;
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    pub fn reveiller_premiere() -> bool {
        let nom = large(REVEIL);
        let h = unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, nom.as_ptr()) };
        if h.is_null() {
            return false;
        }
        let ok = unsafe { SetEvent(h) } != 0;
        unsafe { CloseHandle(h) };
        ok
    }

    pub fn ecouter(quand: impl Fn() + Send + 'static) {
        let nom = large(REVEIL);
        let sa = securite();
        let h: HANDLE = unsafe { CreateEventW(attributs(&sa), 0, 0, nom.as_ptr()) };
        if h.is_null() {
            log::warn!("réveil par une deuxième instance indisponible");
            return;
        }
        let h = h as usize; // une poignée se partage entre fils
        let _ = std::thread::Builder::new().name("reveil".into()).spawn(move || loop {
            unsafe { WaitForSingleObject(h as HANDLE, INFINITE) };
            quand();
        });
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn verrouiller(_attendre: bool) -> bool {
        true
    }
    pub fn reveiller_premiere() -> bool {
        false
    }
    pub fn ecouter(_quand: impl Fn() + Send + 'static) {}
}

/// Vrai si cette instance est la seule (attend jusqu'à 15 s si `attendre`,
/// utile quand on vient de se relancer en administrateur).
pub fn verrouiller(attendre: bool) -> bool {
    imp::verrouiller(attendre)
}

/// Demande à l'instance déjà lancée d'ouvrir sa fenêtre.
pub fn reveiller_premiere() -> bool {
    imp::reveiller_premiere()
}

/// Appelle `quand` (dans un autre fil) chaque fois qu'une deuxième instance
/// demande l'ouverture de la fenêtre.
pub fn ecouter(quand: impl Fn() + Send + 'static) {
    imp::ecouter(quand)
}
