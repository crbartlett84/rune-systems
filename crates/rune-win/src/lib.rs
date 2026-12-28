//! Windows facts shared by every Rune app. Read-only except for [`elevate`] and
//! [`process::end`]; nothing here needs administrator rights to load.
#![cfg(windows)]
pub mod certs;
pub mod elevate;
pub mod error;
pub mod icon;
pub mod process;
pub mod service;
pub mod sign;

pub(crate) fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub(crate) fn text(w: &[u16]) -> String { String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]) }
/// # Safety
/// `p` is null or points at a zero-terminated string.
pub(crate) unsafe fn from_ptr(p: *const u16) -> String {
    if p.is_null() { return String::new(); }
    let mut n = 0;
    unsafe { while *p.add(n) != 0 { n += 1; } String::from_utf16_lossy(std::slice::from_raw_parts(p, n)) }
}
/// A Windows file time as milliseconds since 1970.
pub fn unix_ms(filetime: u64) -> Option<u64> { (filetime > 116_444_736_000_000_000).then(|| (filetime - 116_444_736_000_000_000) / 10_000) }

pub(crate) struct Handle(pub windows_sys::Win32::Foundation::HANDLE);
impl Drop for Handle { fn drop(&mut self) { unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0); } } }
