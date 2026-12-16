//! Capture très réduite de l'écran principal, pour l'effet « Écran ambiant ».

use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN};

/// L'écran principal réduit à `l`×`h` pixels (moyenne de chaque zone).
pub fn capturer(l: i32, h: i32) -> Option<(u32, u32, Vec<[u8; 3]>)> {
    unsafe {
        let (sl, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let ecran = GetDC(std::ptr::null_mut());
        if ecran.is_null() || sl <= 0 || sh <= 0 {
            return None;
        }
        let mem = CreateCompatibleDC(ecran);
        let bmp = CreateCompatibleBitmap(ecran, l, h);
        let ancien = SelectObject(mem, bmp);
        SetStretchBltMode(mem, HALFTONE);
        SetBrushOrgEx(mem, 0, 0, std::ptr::null_mut());
        let ok = StretchBlt(mem, 0, 0, l, h, ecran, 0, 0, sl, sh, SRCCOPY) != 0;
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = l;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        info.bmiHeader.biCompression = BI_RGB;
        let mut px = vec![0u8; (l * h * 4) as usize];
        SelectObject(mem, ancien);
        let lignes = if ok { GetDIBits(mem, bmp, 0, h as u32, px.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS) } else { 0 };
        DeleteObject(bmp);
        DeleteDC(mem);
        ReleaseDC(std::ptr::null_mut(), ecran);
        if lignes <= 0 {
            return None;
        }
        Some((l as u32, h as u32, px.chunks_exact(4).map(|p| [p[2], p[1], p[0]]).collect()))
    }
}
