use crate::wide;
use std::{mem::{size_of, zeroed}, ptr::null_mut};
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Shell::*, WindowsAndMessaging::*}};

/// A program's own icon as 32x32 BGRA, top row first. Call from a worker thread.
pub fn of(path: &str) -> Option<Vec<u8>> {
    unsafe {
        windows_sys::Win32::System::Com::CoInitializeEx(std::ptr::null(), 2);
        let mut i: SHFILEINFOW = zeroed();
        if SHGetFileInfoW(wide(path).as_ptr(), 0, &mut i, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON) == 0 || i.hIcon.is_null() { return None; }
        let px = pixels(i.hIcon);
        DestroyIcon(i.hIcon);
        px
    }
}

unsafe fn pixels(icon: HICON) -> Option<Vec<u8>> {
    unsafe {
        let mut b: BITMAPINFO = zeroed();
        b.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        b.bmiHeader.biWidth = 32;
        b.bmiHeader.biHeight = -32;
        b.bmiHeader.biPlanes = 1;
        b.bmiHeader.biBitCount = 32;
        let dc = CreateCompatibleDC(null_mut());
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &b, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut out = None;
        if !bmp.is_null() && !bits.is_null() {
            let old = SelectObject(dc, bmp as _);
            let drawn = DrawIconEx(dc, 0, 0, icon, 32, 32, 0, null_mut(), DI_NORMAL);
            GdiFlush();
            if drawn != 0 {
                let mut v = std::slice::from_raw_parts(bits as *const u8, 32 * 32 * 4).to_vec();
                // Old icons have no transparency of their own.
                if v.chunks_exact(4).all(|p| p[3] == 0) { for p in v.chunks_exact_mut(4) { if p[..3] != [0, 0, 0] { p[3] = 255; } } }
                // Windows hands colours already multiplied by their opacity. Undo that.
                else { for p in v.chunks_exact_mut(4) { let a = p[3] as u32; if a > 0 && a < 255 { for c in &mut p[..3] { *c = (*c as u32 * 255 / a).min(255) as u8; } } } }
                out = Some(v);
            }
            SelectObject(dc, old);
            DeleteObject(bmp as _);
        }
        DeleteDC(dc);
        out
    }
}
