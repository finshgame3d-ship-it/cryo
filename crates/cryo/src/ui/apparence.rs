//! Couleurs de Windows (accent, mode clair/sombre), effets Acrylique/Mica
//! derrière la fenêtre, et pipette à l'écran.

use slint::Color;

/// Luminance relative (0 = noir, 1 = blanc), formule WCAG.
pub fn luminance(c: Color) -> f32 {
    let f = |v: u8| {
        let v = v as f32 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * f(c.red()) + 0.7152 * f(c.green()) + 0.0722 * f(c.blue())
}

fn melanger(a: Color, b: Color, t: f32) -> Color {
    let m = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color::from_rgb_u8(m(a.red(), b.red()), m(a.green(), b.green()), m(a.blue(), b.blue()))
}

/// Ajuste l'accent pour qu'il reste lisible sur le fond (clair ou sombre),
/// et choisit la couleur du texte posé dessus.
pub fn accent_lisible(c: Color, fond_clair: bool) -> (Color, Color) {
    let mut a = Color::from_rgb_u8(c.red(), c.green(), c.blue());
    if fond_clair {
        let mut i = 0;
        while luminance(a) > 0.30 && i < 12 {
            a = melanger(a, Color::from_rgb_u8(0, 0, 0), 0.12);
            i += 1;
        }
    } else {
        let mut i = 0;
        while luminance(a) < 0.30 && i < 12 {
            a = melanger(a, Color::from_rgb_u8(255, 255, 255), 0.15);
            i += 1;
        }
    }
    let sur = if luminance(a) > 0.36 {
        melanger(a, Color::from_rgb_u8(0, 0, 0), 0.86)
    } else {
        Color::from_rgb_u8(255, 255, 255)
    };
    (a, sur)
}

pub fn depuis_hex(s: &str) -> Option<Color> {
    let c = cryo_rendu::Couleur::depuis_hex(s.trim())?;
    Some(Color::from_argb_u8(c.a, c.r, c.g, c.b))
}

pub fn en_hex(c: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", c.red(), c.green(), c.blue())
}

pub fn vers_couleur(c: Color) -> cryo_rendu::Couleur {
    cryo_rendu::Couleur::rgba(c.red(), c.green(), c.blue(), c.alpha())
}

pub fn depuis_couleur(c: cryo_rendu::Couleur) -> Color {
    Color::from_argb_u8(c.a, c.r, c.g, c.b)
}

#[cfg(windows)]
mod windows {
    use slint::Color;
    use windows_sys::Win32::Foundation::{HWND, POINT};
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
    use windows_sys::Win32::System::Registry::{RegGetValueW, HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD};
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCursorPos;

    fn large(s: &str) -> Vec<u16> {
        s.encode_utf16().chain([0]).collect()
    }

    fn lire_registre(cle: &str, valeur: &str, binaire: bool, tampon: &mut [u8]) -> Option<usize> {
        let (c, v) = (large(cle), large(valeur));
        let mut taille = tampon.len() as u32;
        let drapeau = if binaire { RRF_RT_REG_BINARY } else { RRF_RT_REG_DWORD };
        let r = unsafe {
            RegGetValueW(HKEY_CURRENT_USER, c.as_ptr(), v.as_ptr(), drapeau, std::ptr::null_mut(),
                         tampon.as_mut_ptr().cast(), &mut taille)
        };
        (r == 0).then_some(taille as usize)
    }

    fn dword(cle: &str, valeur: &str) -> Option<u32> {
        let mut t = [0u8; 4];
        lire_registre(cle, valeur, false, &mut t).map(|_| u32::from_le_bytes(t))
    }

    /// Mode clair des applications (Paramètres › Personnalisation › Couleurs).
    pub fn systeme_clair() -> bool {
        dword("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize", "AppsUseLightTheme")
            .map(|v| v != 0)
            .unwrap_or(false)
    }

    /// Couleur d'accent de Windows : la nuance claire pour un fond sombre,
    /// la nuance normale pour un fond clair (comme le fait Windows).
    pub fn accent_windows(pour_fond_clair: bool) -> Option<Color> {
        let mut p = [0u8; 32];
        if let Some(n) = lire_registre("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent",
                                       "AccentPalette", true, &mut p) {
            if n >= 32 {
                // 8 nuances RGBA : claire 3, claire 2, claire 1, accent, foncée 1…
                let i = if pour_fond_clair { 4 } else { 1 } * 4;
                return Some(Color::from_rgb_u8(p[i], p[i + 1], p[i + 2]));
            }
        }
        // AccentColor : 0xAABBGGRR
        dword("Software\\Microsoft\\Windows\\DWM", "AccentColor")
            .map(|v| Color::from_rgb_u8((v & 0xff) as u8, ((v >> 8) & 0xff) as u8, ((v >> 16) & 0xff) as u8))
    }

    const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
    const DWMWA_CAPTION_COLOR: u32 = 35;
    const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
    const DWMSBT_NONE: u32 = 1;
    const DWMSBT_MAINWINDOW: u32 = 2; // Mica
    const DWMSBT_TRANSIENTWINDOW: u32 = 3; // Acrylique de Windows 11 (22H2+)
    const COULEUR_PAR_DEFAUT: u32 = 0xFFFF_FFFF;

    fn hwnd(fenetre: &slint::Window) -> Option<HWND> {
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        let poignee = fenetre.window_handle();
        let h = poignee.window_handle().ok()?;
        match h.as_raw() {
            RawWindowHandle::Win32(w) => Some(w.hwnd.get() as HWND),
            _ => None,
        }
    }

    fn attribut(h: HWND, attr: u32, valeur: u32) -> bool {
        unsafe { DwmSetWindowAttribute(h, attr, (&valeur as *const u32).cast(), 4) >= 0 }
    }

    // Fonction non documentée de user32 (utilisée par Windows lui-même pour le
    // flou de la barre des tâches) : flou derrière une fenêtre transparente.
    #[repr(C)]
    struct PolitiqueAccent {
        etat: u32,
        drapeaux: u32,
        couleur: u32,
        animation: u32,
    }
    #[repr(C)]
    struct DonneesComposition {
        attribut: u32,
        donnees: *mut core::ffi::c_void,
        taille: usize,
    }
    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_BLURBEHIND: u32 = 3;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

    /// Windows ne propose pas de rayon de flou réglable : seulement le flou
    /// « léger » (celui de Windows 7/10) et le flou « fort » (Acrylique).
    fn flou_derriere(h: HWND, niveau: u8) -> bool {
        use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
        type Fonction = unsafe extern "system" fn(HWND, *mut DonneesComposition) -> i32;
        let module = unsafe { GetModuleHandleW(large("user32.dll").as_ptr()) };
        if module.is_null() {
            return false;
        }
        let Some(f) = (unsafe { GetProcAddress(module, b"SetWindowCompositionAttribute\0".as_ptr()) }) else { return false };
        let f: Fonction = unsafe { std::mem::transmute(f) };
        let mut politique = PolitiqueAccent {
            etat: match niveau { 0 => ACCENT_DISABLED, 1 => ACCENT_ENABLE_BLURBEHIND, _ => ACCENT_ENABLE_ACRYLICBLURBEHIND },
            drapeaux: 0,
            // Acrylique sans teinte (alpha 1 : à 0, certaines versions de Windows peignent en noir)
            couleur: 0x0100_0000,
            animation: 0,
        };
        let mut donnees = DonneesComposition {
            attribut: WCA_ACCENT_POLICY,
            donnees: (&mut politique as *mut PolitiqueAccent).cast(),
            taille: std::mem::size_of::<PolitiqueAccent>(),
        };
        unsafe { f(h, &mut donnees) != 0 }
    }

    fn colorref(c: Color) -> u32 {
        c.red() as u32 | (c.green() as u32) << 8 | (c.blue() as u32) << 16
    }

    /// Applique l'apparence au cadre de la fenêtre. Renvoie vrai si l'effet
    /// demandé est actif (fenêtre transparente pour Acrylique, Mica de Windows 11).
    ///
    /// - Acrylique : pas de matière Windows ; la fenêtre est simplement
    ///   transparente (Cryo dessine un voile à l'opacité choisie), avec un flou
    ///   optionnel derrière. On voit les autres fenêtres.
    /// - Mica : la matière de Windows 11 (le fond d'écran, teinté).
    /// - Sombre, Noir, Clair : opaque, barre de titre de la même couleur.
    ///
    /// `acrylique_systeme` : avec Acrylique, demande le flou de Windows 11
    /// (secours quand le flou maison par la Loupe est impossible). Renvoie
    /// (effet actif, acrylique de Windows accepté).
    pub fn appliquer_effet(fenetre: &slint::Window, apparence: &str, sombre: bool, legende: Option<Color>,
                           acrylique_systeme: bool) -> (bool, bool) {
        let Some(h) = hwnd(fenetre) else { return (false, false) };
        attribut(h, DWMWA_USE_IMMERSIVE_DARK_MODE, sombre as u32);
        let (effet, matiere) = match apparence {
            "acrylique" if acrylique_systeme => (true, DWMSBT_TRANSIENTWINDOW),
            "acrylique" => (true, DWMSBT_NONE),
            "mica" => (false, DWMSBT_MAINWINDOW),
            _ => (false, DWMSBT_NONE),
        };
        let matiere_ok = attribut(h, DWMWA_SYSTEMBACKDROP_TYPE, matiere) && matiere != DWMSBT_NONE;
        if matiere_ok {
            // La matière de Windows doit passer sous toute la fenêtre, pas seulement le cadre
            use windows_sys::Win32::Graphics::Dwm::DwmExtendFrameIntoClientArea;
            use windows_sys::Win32::UI::Controls::MARGINS;
            let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            unsafe { DwmExtendFrameIntoClientArea(h, &m) };
        }
        let mica_ok = matiere_ok && matiere == DWMSBT_MAINWINDOW;
        let acrylique_ok = matiere_ok && matiere == DWMSBT_TRANSIENTWINDOW;
        // L'ancien flou non documenté de user32 ne sert plus (ne marche pas partout)
        flou_derriere(h, 0);
        let legende = match (apparence, legende) {
            ("mica", _) | (_, None) => COULEUR_PAR_DEFAUT,
            (_, Some(c)) => colorref(c),
        };
        attribut(h, DWMWA_CAPTION_COLOR, legende);
        (effet || mica_ok, acrylique_ok)
    }

    /// Couleur du pixel sous la souris.
    pub fn pixel_sous_souris() -> Option<Color> {
        let mut p = POINT { x: 0, y: 0 };
        if unsafe { GetCursorPos(&mut p) } == 0 {
            return None;
        }
        pixel_a(p.x, p.y)
    }

    /// Couleur d'un point de l'écran. Copie d'un pixel (BitBlt) : GetPixel sur
    /// l'écran renvoie souvent « invalide » avec la composition de Windows.
    pub fn pixel_a(x: i32, y: i32) -> Option<Color> {
        if let Some((_, _, px)) = capturer_zone((x, y, 1, 1), 1) {
            return Some(Color::from_rgb_u8(px[0], px[1], px[2]));
        }
        let dc = unsafe { GetDC(std::ptr::null_mut()) };
        if dc.is_null() {
            return None;
        }
        let c = unsafe { GetPixel(dc, x, y) };
        unsafe { ReleaseDC(std::ptr::null_mut(), dc) };
        (c != 0xFFFF_FFFF).then(|| Color::from_rgb_u8((c & 0xff) as u8, ((c >> 8) & 0xff) as u8, ((c >> 16) & 0xff) as u8))
    }

    // ---- Pipette : crochet souris ----
    //
    // Un crochet bas niveau (WH_MOUSE_LL) voit chaque clic, même très bref
    // (tap de pavé tactile), où qu'il soit, et l'avale : la fenêtre sous la
    // souris ne reçoit pas le clic. Clic droit ou Échap : annulé.

    use std::sync::atomic::{AtomicBool, AtomicI32, AtomicIsize, Ordering};
    static CROCHET: AtomicIsize = AtomicIsize::new(0);
    static CLIC: AtomicBool = AtomicBool::new(false);
    static ANNULE: AtomicBool = AtomicBool::new(false);
    static CLIC_X: AtomicI32 = AtomicI32::new(0);
    static CLIC_Y: AtomicI32 = AtomicI32::new(0);

    unsafe extern "system" fn crochet_souris(code: i32, w: usize, l: isize) -> isize {
        use windows_sys::Win32::UI::WindowsAndMessaging::*;
        if code >= 0 && l != 0 {
            let info = &*(l as *const MSLLHOOKSTRUCT);
            match w as u32 {
                WM_LBUTTONDOWN => {
                    CLIC_X.store(info.pt.x, Ordering::SeqCst);
                    CLIC_Y.store(info.pt.y, Ordering::SeqCst);
                    CLIC.store(true, Ordering::SeqCst);
                    return 1;
                }
                WM_LBUTTONUP => return 1,
                WM_RBUTTONDOWN => { ANNULE.store(true, Ordering::SeqCst); return 1; }
                WM_RBUTTONUP => return 1,
                _ => {}
            }
        }
        CallNextHookEx(std::ptr::null_mut(), code, w, l)
    }

    /// Pose le crochet (sur le fil de l'interface, qui traite les messages).
    pub fn pipette_armer() -> bool {
        use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowsHookExW, WH_MOUSE_LL};
        pipette_desarmer();
        CLIC.store(false, Ordering::SeqCst);
        ANNULE.store(false, Ordering::SeqCst);
        let h = unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(crochet_souris), GetModuleHandleW(std::ptr::null()), 0) };
        if h.is_null() {
            log::warn!("pipette : crochet souris refusé (erreur {})", unsafe { windows_sys::Win32::Foundation::GetLastError() });
            return false;
        }
        CROCHET.store(h as isize, Ordering::SeqCst);
        true
    }

    pub fn pipette_desarmer() {
        use windows_sys::Win32::UI::WindowsAndMessaging::UnhookWindowsHookEx;
        let h = CROCHET.swap(0, Ordering::SeqCst);
        if h != 0 {
            unsafe { UnhookWindowsHookEx(h as _) };
        }
    }

    /// Le clic reçu par le crochet, s'il y en a eu un (position à l'écran).
    pub fn pipette_clic() -> Option<(i32, i32)> {
        CLIC.swap(false, Ordering::SeqCst).then(|| (CLIC_X.load(Ordering::SeqCst), CLIC_Y.load(Ordering::SeqCst)))
    }

    pub fn pipette_annulee() -> bool {
        ANNULE.load(Ordering::SeqCst) || echap()
    }

    pub fn bouton_gauche() -> bool {
        unsafe { GetAsyncKeyState(0x01) as u16 & 0x8000 != 0 }
    }

    pub fn echap() -> bool {
        unsafe { GetAsyncKeyState(0x1B) as u16 & 0x8000 != 0 }
    }

    pub const PIPETTE_DISPONIBLE: bool = true;

    /// Met un texte dans le presse-papiers (via clip.exe, sans fenêtre).
    pub fn copier(texte: &str) -> bool {
        use std::io::Write;
        use std::os::windows::process::CommandExt;
        let Ok(mut p) = std::process::Command::new("clip").stdin(std::process::Stdio::piped())
            .creation_flags(0x0800_0000).spawn() else { return false };
        let ok = p.stdin.take().map(|mut s| s.write_all(texte.as_bytes()).is_ok()).unwrap_or(false);
        ok && p.wait().map(|s| s.success()).unwrap_or(false)
    }

    /// Exclut (ou non) la fenêtre des captures d'écran : nécessaire pour le
    /// flou maison, sinon Cryo se capturerait lui-même. Windows 10 2004+.
    pub fn exclure_de_capture(fenetre: &slint::Window, oui: bool) -> bool {
        use windows_sys::Win32::UI::WindowsAndMessaging::{SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};
        let Some(h) = hwnd(fenetre) else { return false };
        unsafe { SetWindowDisplayAffinity(h, if oui { WDA_EXCLUDEFROMCAPTURE } else { WDA_NONE }) != 0 }
    }

    /// Zone cliente de la fenêtre, en coordonnées de l'écran (x, y, l, h).
    pub fn zone_client(fenetre: &slint::Window) -> Option<(i32, i32, i32, i32)> {
        use windows_sys::Win32::Foundation::RECT;
        use windows_sys::Win32::Graphics::Gdi::ClientToScreen;
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetClientRect, IsIconic};
        let h = hwnd(fenetre)?;
        if unsafe { IsIconic(h) } != 0 {
            return None;
        }
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if unsafe { GetClientRect(h, &mut r) } == 0 {
            return None;
        }
        let mut p = POINT { x: 0, y: 0 };
        unsafe { ClientToScreen(h, &mut p) };
        let (l, ht) = (r.right - r.left, r.bottom - r.top);
        (l > 0 && ht > 0).then_some((p.x, p.y, l, ht))
    }

    /// Poignée de la fenêtre, en entier (transmissible à un autre fil).
    pub fn hwnd_brut(fenetre: &slint::Window) -> Option<isize> {
        hwnd(fenetre).map(|h| h as isize)
    }

    /// Un logiciel d'enregistrement ou de diffusion connu tourne-t-il ? Cryo
    /// passe alors à un fond uni. Discord et Teams ne disent pas s'ils partagent.
    pub fn enregistrement_en_cours() -> bool {
        use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
        use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS};
        const CONNUS: &[&str] = &["obs64.exe", "obs32.exe", "obs.exe", "streamlabs obs.exe", "streamlabs desktop.exe",
                                  "xsplit.core.exe", "bandicam.exe", "action_x64.exe", "camtasia.exe", "camrecorder.exe",
                                  // Zoom ne lance CptHost que pendant un partage d'écran
                                  "cpthost.exe"];
        unsafe {
            let instantane = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if instantane == INVALID_HANDLE_VALUE || instantane.is_null() {
                return false;
            }
            let mut e: PROCESSENTRY32W = std::mem::zeroed();
            e.dwSize = std::mem::size_of::<PROCESSENTRY32W>() as u32;
            let mut trouve = false;
            let mut ok = Process32FirstW(instantane, &mut e) != 0;
            while ok && !trouve {
                let n = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
                let nom = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase();
                trouve = CONNUS.contains(&nom.as_str());
                ok = Process32NextW(instantane, &mut e) != 0;
            }
            CloseHandle(instantane);
            trouve
        }
    }

    // ---- Loupe (API Magnification) ----
    //
    // La Loupe de Windows sait capturer l'écran en ignorant des fenêtres
    // précises (MagSetWindowFilterList). Cryo s'ignore lui-même : il voit les
    // fenêtres derrière lui sans se cacher d'OBS ou de Discord. La fonction
    // qui rend l'image (MagSetImageScalingCallback) est dépréciée : si elle ne
    // donne rien, Cryo passe à l'Acrylique de Windows 11.

    use std::cell::RefCell;
    use windows_sys::Win32::Foundation::{BOOL, HINSTANCE, LPARAM, LRESULT, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::HRGN;
    use windows_sys::Win32::UI::Magnification::*;

    thread_local! {
        /// Dernière image rendue par la Loupe, déjà réduite : (l, h, RGBA).
        static TRAME: RefCell<Option<(u32, u32, Vec<u8>)>> = const { RefCell::new(None) };
        /// Réduction voulue pour la prochaine image.
        static REDUCTION: std::cell::Cell<u32> = const { std::cell::Cell::new(4) };
    }

    unsafe extern "system" fn rappel_loupe(_h: HWND, src: *mut core::ffi::c_void, entete: MAGIMAGEHEADER,
                                           _dst: *mut core::ffi::c_void, _entete_dst: MAGIMAGEHEADER,
                                           _a: RECT, _b: RECT, _r: HRGN) -> BOOL {
        let (l, h, pas) = (entete.width as usize, entete.height as usize, entete.stride as usize);
        if src.is_null() || l == 0 || h == 0 || pas < l * 4 {
            return 1;
        }
        let k = REDUCTION.with(|r| r.get()).max(1) as usize;
        let donnees = std::slice::from_raw_parts((src as *const u8).add(entete.offset as usize), pas * h);
        // Réduction ÷k par moyenne de blocs, BGRA -> RGBA
        let (lr, hr) = ((l / k).max(1), (h / k).max(1));
        let mut px = vec![0u8; lr * hr * 4];
        for y in 0..hr {
            for x in 0..lr {
                let mut somme = [0u32; 3];
                let mut n = 0;
                for dy in 0..k.min(h - y * k) {
                    let ligne = &donnees[(y * k + dy) * pas..];
                    for dx in 0..k.min(l - x * k) {
                        let p = &ligne[(x * k + dx) * 4..][..4];
                        somme[0] += p[2] as u32;
                        somme[1] += p[1] as u32;
                        somme[2] += p[0] as u32;
                        n += 1;
                    }
                }
                let d = &mut px[(y * lr + x) * 4..][..4];
                let n = n.max(1);
                d[0] = (somme[0] / n) as u8;
                d[1] = (somme[1] / n) as u8;
                d[2] = (somme[2] / n) as u8;
                d[3] = 255;
            }
        }
        TRAME.with(|t| *t.borrow_mut() = Some((lr as u32, hr as u32, px)));
        1
    }

    unsafe extern "system" fn proc_hote(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, w, l)
    }

    /// Loupe utilisable depuis le seul fil qui l'a créée.
    pub struct Loupe {
        hote: HWND,
        loupe: HWND,
        taille: (i32, i32),
    }

    impl Loupe {
        /// `exclue` : la fenêtre de Cryo, ignorée par la capture.
        pub fn nouvelle(exclue: isize) -> Option<Self> {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
            unsafe {
                if MagInitialize() == 0 {
                    return None;
                }
                let instance: HINSTANCE = GetModuleHandleW(std::ptr::null());
                let classe = large("CryoLoupeHote");
                let wc = WNDCLASSEXW {
                    cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                    style: 0,
                    lpfnWndProc: Some(proc_hote),
                    cbClsExtra: 0,
                    cbWndExtra: 0,
                    hInstance: instance,
                    hIcon: std::ptr::null_mut(),
                    hCursor: std::ptr::null_mut(),
                    hbrBackground: std::ptr::null_mut(),
                    lpszMenuName: std::ptr::null(),
                    lpszClassName: classe.as_ptr(),
                    hIconSm: std::ptr::null_mut(),
                };
                RegisterClassExW(&wc); // échoue sans gravité si la classe existe déjà
                // Fenêtre hôte invisible (transparente, hors écran, sans clic)
                let hote = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
                                           classe.as_ptr(), large("Cryo flou").as_ptr(), WS_POPUP,
                                           -32000, -32000, 16, 16, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
                if hote.is_null() {
                    MagUninitialize();
                    return None;
                }
                SetLayeredWindowAttributes(hote, 0, 0, LWA_ALPHA);
                let loupe = CreateWindowExW(0, WC_MAGNIFIER, large("").as_ptr(), WS_CHILD | WS_VISIBLE,
                                            0, 0, 16, 16, hote, std::ptr::null_mut(), instance, std::ptr::null());
                if loupe.is_null() {
                    DestroyWindow(hote);
                    MagUninitialize();
                    return None;
                }
                ShowWindow(hote, SW_SHOWNOACTIVATE);
                let mut filtre = [exclue as HWND, hote];
                let ok = MagSetWindowFilterList(loupe, MW_FILTERMODE_EXCLUDE, 2, filtre.as_mut_ptr()) != 0
                    && MagSetImageScalingCallback(loupe, Some(rappel_loupe)) != 0;
                let l = Self { hote, loupe, taille: (16, 16) };
                ok.then_some(l)
            }
        }

        /// Image (réduite ÷`reduction`, RGBA) de l'écran dans la zone, sans Cryo.
        pub fn capturer(&mut self, zone: (i32, i32, i32, i32), reduction: u32) -> Option<(u32, u32, Vec<u8>)> {
            use windows_sys::Win32::Graphics::Gdi::{InvalidateRect, UpdateWindow};
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            let (x, y, l, h) = zone;
            unsafe {
                if self.taille != (l, h) {
                    SetWindowPos(self.hote, std::ptr::null_mut(), -32000, -32000, l, h, SWP_NOACTIVATE | SWP_NOZORDER);
                    SetWindowPos(self.loupe, std::ptr::null_mut(), 0, 0, l, h, SWP_NOACTIVATE | SWP_NOZORDER);
                    self.taille = (l, h);
                }
                REDUCTION.with(|r| r.set(reduction));
                TRAME.with(|t| *t.borrow_mut() = None);
                MagSetWindowSource(self.loupe, RECT { left: x, top: y, right: x + l, bottom: y + h });
                if TRAME.with(|t| t.borrow().is_none()) {
                    // Certaines versions ne rendent qu'au dessin de la fenêtre
                    InvalidateRect(self.loupe, std::ptr::null(), 1);
                    UpdateWindow(self.loupe);
                }
                // Messages des fenêtres de ce fil
                let mut m: MSG = std::mem::zeroed();
                while PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 {
                    TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            TRAME.with(|t| t.borrow_mut().take())
        }
    }

    impl Drop for Loupe {
        fn drop(&mut self) {
            unsafe {
                windows_sys::Win32::UI::WindowsAndMessaging::DestroyWindow(self.hote);
                MagUninitialize();
            }
        }
    }

    /// Chemin du fond d'écran de Windows et taille de l'écran principal.
    pub fn fond_ecran() -> Option<(std::path::PathBuf, u32, u32)> {
        use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETDESKWALLPAPER};
        let mut tampon = [0u16; 520];
        let ok = unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, tampon.len() as u32, tampon.as_mut_ptr().cast(), 0) } != 0;
        let n = tampon.iter().position(|&c| c == 0).unwrap_or(0);
        if !ok || n == 0 {
            return None;
        }
        let chemin = std::path::PathBuf::from(String::from_utf16_lossy(&tampon[..n]));
        let (l, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        (l > 0 && h > 0).then_some((chemin, l as u32, h as u32))
    }

    /// Copie réduite (÷`reduction`) de l'écran dans cette zone, en RGBA.
    /// Utilisable depuis n'importe quel fil.
    pub fn capturer_zone(zone: (i32, i32, i32, i32), reduction: i32) -> Option<(u32, u32, Vec<u8>)> {
        use windows_sys::Win32::Graphics::Gdi::*;
        let (x, y, l, h) = zone;
        let (lr, hr) = ((l / reduction).max(1), (h / reduction).max(1));
        unsafe {
            let ecran = GetDC(std::ptr::null_mut());
            if ecran.is_null() {
                return None;
            }
            let mem = CreateCompatibleDC(ecran);
            let bmp = CreateCompatibleBitmap(ecran, lr, hr);
            let ancien = SelectObject(mem, bmp);
            SetStretchBltMode(mem, HALFTONE);
            SetBrushOrgEx(mem, 0, 0, std::ptr::null_mut());
            let ok = StretchBlt(mem, 0, 0, lr, hr, ecran, x, y, l, h, SRCCOPY) != 0;
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = lr;
            info.bmiHeader.biHeight = -hr; // lignes de haut en bas
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            info.bmiHeader.biCompression = BI_RGB;
            let mut px = vec![0u8; (lr * hr * 4) as usize];
            SelectObject(mem, ancien);
            let lignes = if ok {
                GetDIBits(mem, bmp, 0, hr as u32, px.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS)
            } else { 0 };
            DeleteObject(bmp);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), ecran);
            if lignes <= 0 {
                return None;
            }
            for p in px.chunks_exact_mut(4) {
                p.swap(0, 2); // BGRA -> RGBA
                p[3] = 255;
            }
            Some((lr as u32, hr as u32, px))
        }
    }
}

#[cfg(not(windows))]
mod autres {
    use slint::Color;
    pub fn systeme_clair() -> bool {
        false
    }
    pub fn accent_windows(_pour_fond_clair: bool) -> Option<Color> {
        None
    }
    pub fn appliquer_effet(_f: &slint::Window, _a: &str, _sombre: bool, _legende: Option<Color>, _acrylique: bool) -> (bool, bool) {
        (false, false)
    }
    pub fn hwnd_brut(_fenetre: &slint::Window) -> Option<isize> {
        None
    }
    pub fn enregistrement_en_cours() -> bool {
        false
    }
    /// Pas de Loupe hors Windows.
    pub struct Loupe;
    impl Loupe {
        pub fn nouvelle(_exclue: isize) -> Option<Self> {
            None
        }
        pub fn capturer(&mut self, _zone: (i32, i32, i32, i32), _reduction: u32) -> Option<(u32, u32, Vec<u8>)> {
            None
        }
    }
    pub fn pixel_sous_souris() -> Option<Color> {
        None
    }
    pub fn bouton_gauche() -> bool {
        false
    }
    pub fn echap() -> bool {
        false
    }
    pub const PIPETTE_DISPONIBLE: bool = false;
    pub fn copier(_texte: &str) -> bool {
        false
    }
    pub fn pixel_a(_x: i32, _y: i32) -> Option<Color> {
        None
    }
    pub fn pipette_armer() -> bool {
        false
    }
    pub fn pipette_desarmer() {}
    pub fn pipette_clic() -> Option<(i32, i32)> {
        None
    }
    pub fn pipette_annulee() -> bool {
        false
    }
    pub fn exclure_de_capture(_fenetre: &slint::Window, _oui: bool) -> bool {
        false
    }
    pub fn zone_client(fenetre: &slint::Window) -> Option<(i32, i32, i32, i32)> {
        let (p, t) = (fenetre.position(), fenetre.size());
        (t.width > 0).then_some((p.x, p.y, t.width as i32, t.height as i32))
    }
    /// Hors Windows : fond donné par CRYO_FOND_ECRAN (tests), écran 1400×900.
    pub fn fond_ecran() -> Option<(std::path::PathBuf, u32, u32)> {
        std::env::var_os("CRYO_FOND_ECRAN").map(|p| (p.into(), 1400, 900))
    }
    pub fn capturer_zone(_zone: (i32, i32, i32, i32), _reduction: i32) -> Option<(u32, u32, Vec<u8>)> {
        None
    }
}

#[cfg(windows)]
pub use windows::*;
#[cfg(not(windows))]
pub use autres::*;

/// Fond d'écran mis à la taille de l'écran ÷ `reduction` (mode « remplir »
/// de Windows : couvre l'écran, recadré au centre).
pub fn preparer_fond(img: &image::RgbaImage, ecran_l: u32, ecran_h: u32, reduction: u32) -> image::RgbaImage {
    let (l, h) = ((ecran_l / reduction).max(1), (ecran_h / reduction).max(1));
    let e = (l as f32 / img.width() as f32).max(h as f32 / img.height() as f32);
    let (nl, nh) = (((img.width() as f32 * e).ceil() as u32).max(l), ((img.height() as f32 * e).ceil() as u32).max(h));
    let grand = image::imageops::resize(img, nl, nh, image::imageops::FilterType::Triangle);
    image::imageops::crop_imm(&grand, (nl - l) / 2, (nh - h) / 2, l, h).to_image()
}

/// Morceau du fond (déjà réduit) sous la zone de la fenêtre (en pixels de
/// l'écran). Ce qui dépasse de l'écran reprend le bord le plus proche.
pub fn decouper_fond(fond: &image::RgbaImage, zone: (i32, i32, i32, i32), reduction: i32) -> (u32, u32, Vec<u8>) {
    let (x, y, l, h) = zone;
    let (lr, hr) = ((l / reduction).max(1), (h / reduction).max(1));
    let (fx, fy) = (x / reduction, y / reduction);
    let (fl, fh) = (fond.width() as i32, fond.height() as i32);
    let mut px = Vec::with_capacity((lr * hr * 4) as usize);
    for j in 0..hr {
        let sy = (fy + j).clamp(0, fh - 1) as u32;
        for i in 0..lr {
            let sx = (fx + i).clamp(0, fl - 1) as u32;
            px.extend_from_slice(&fond.get_pixel(sx, sy).0);
        }
    }
    for p in px.chunks_exact_mut(4) {
        p[3] = 255;
    }
    (lr as u32, hr as u32, px)
}

/// Flou « boîte » en 3 passes (proche d'un flou gaussien) sur une image RGBA,
/// rayon en pixels. Coût indépendant du rayon.
pub fn flouter(px: &mut [u8], l: usize, h: usize, rayon: usize) {
    if rayon == 0 || l == 0 || h == 0 {
        return;
    }
    let mut tmp = vec![0u8; px.len()];
    for _ in 0..3 {
        passe(px, &mut tmp, l, h, rayon, true);
        passe(&tmp, px, l, h, rayon, false);
    }
}

/// Moyenne glissante horizontale (ou verticale) de `src` vers `dst`.
fn passe(src: &[u8], dst: &mut [u8], l: usize, h: usize, r: usize, horizontal: bool) {
    let (n, lignes) = if horizontal { (l, h) } else { (h, l) };
    let indice = |ligne: usize, i: usize| if horizontal { (ligne * l + i) * 4 } else { (i * l + ligne) * 4 };
    let fenetre = (2 * r + 1) as u32;
    for ligne in 0..lignes {
        for c in 0..3 {
            let lire = |i: isize| src[indice(ligne, i.clamp(0, n as isize - 1) as usize) + c] as u32;
            let mut somme: u32 = (-(r as isize)..=r as isize).map(lire).sum();
            for i in 0..n {
                dst[indice(ligne, i) + c] = (somme / fenetre) as u8;
                somme += lire(i as isize + r as isize + 1);
                somme -= lire(i as isize - r as isize);
            }
        }
        for i in 0..n {
            dst[indice(ligne, i) + 3] = 255;
        }
    }
}

/// Accent par défaut si Windows ne donne rien (Linux, registre vide).
pub fn accent_par_defaut() -> Color {
    Color::from_rgb_u8(0x3e, 0xc7, 0xff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_sombre_eclairci_sur_fond_sombre() {
        let bleu_windows = Color::from_rgb_u8(0x00, 0x5a, 0x9e);
        let (a, sur) = accent_lisible(bleu_windows, false);
        assert!(luminance(a) >= 0.30, "accent trop sombre : {a:?}");
        assert!(luminance(sur) < 0.1, "texte sur l'accent clair : sombre attendu");
    }

    #[test]
    fn accent_clair_assombri_sur_fond_clair() {
        let cyan = Color::from_rgb_u8(0x7f, 0xd8, 0xff);
        let (a, sur) = accent_lisible(cyan, true);
        assert!(luminance(a) <= 0.30);
        assert_eq!((sur.red(), sur.green(), sur.blue()), (255, 255, 255));
    }

    #[test]
    fn flou_adoucit_un_bord() {
        let (l, h) = (16, 4);
        let mut px = vec![0u8; l * h * 4];
        for y in 0..h {
            for x in 8..l {
                px[(y * l + x) * 4..][..3].copy_from_slice(&[255, 255, 255]);
            }
        }
        flouter(&mut px, l, h, 2);
        let v = |x: usize| px[(l + x) * 4];
        assert!(v(0) < 5 && v(15) > 250, "les extrémités restent proches de l'origine");
        assert!(v(7) > 40 && v(7) < 215 && v(8) > 40 && v(8) < 215, "le bord est adouci : {} {}", v(7), v(8));
        assert!(v(6) < v(7) && v(7) < v(8) && v(8) < v(9));
    }

    #[test]
    fn decoupe_du_fond_d_ecran() {
        // Écran 400×200, fond moitié rouge / moitié bleu
        let mut img = image::RgbaImage::from_pixel(800, 400, image::Rgba([255, 0, 0, 255]));
        for y in 0..400 { for x in 400..800 { img.put_pixel(x, y, image::Rgba([0, 0, 255, 255])); } }
        let fond = preparer_fond(&img, 400, 200, 4);
        assert_eq!(fond.dimensions(), (100, 50));
        // Fenêtre à droite de l'écran et qui en dépasse : bleu partout
        let (l, h, px) = decouper_fond(&fond, (240, 20, 400, 120), 4);
        assert_eq!((l, h), (100, 30));
        assert!(px.chunks_exact(4).all(|p| p[2] > 200 && p[0] < 50));
        // Fenêtre à gauche : rouge
        let (_, _, px) = decouper_fond(&fond, (-80, 0, 120, 80), 4);
        assert!(px.chunks_exact(4).all(|p| p[0] > 200));
    }

    #[test]
    fn hex_aller_retour() {
        let c = depuis_hex("#7fd8ff").unwrap();
        assert_eq!(en_hex(c), "#7fd8ff");
        assert!(depuis_hex("#zzz").is_none());
        assert_eq!(depuis_hex("#ffffff14").unwrap().alpha(), 0x14);
    }
}
