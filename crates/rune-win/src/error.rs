//! What a Windows error code means, in Windows' own words. Looks up tables on
//! this PC only.
use windows_sys::Win32::System::{Diagnostics::Debug::*, LibraryLoader::*};
use std::ptr::{null, null_mut};

/// Text for a Win32 code, an HRESULT or an NTSTATUS.
pub fn explain(code: u32) -> Option<String> {
    let ask = |flags: u32, module: *mut core::ffi::c_void, code: u32| unsafe {
        let mut buf = [0u16; 1024];
        let n = FormatMessageW(flags | FORMAT_MESSAGE_IGNORE_INSERTS | 255, module as _, code, 0, buf.as_mut_ptr(), 1024, null());
        (n > 0).then(|| String::from_utf16_lossy(&buf[..n as usize]).trim().to_string()).filter(|s| !s.is_empty())
    };
    if let Some(s) = ask(FORMAT_MESSAGE_FROM_SYSTEM, null_mut(), code) { return Some(s); }
    // 0x8007xxxx wraps a plain Win32 code.
    if code >> 16 == 0x8007 && let Some(s) = ask(FORMAT_MESSAGE_FROM_SYSTEM, null_mut(), code & 0xFFFF) { return Some(s); }
    for (dll, load) in [("wuapi.dll", true), ("wuaueng.dll", true), ("CbsMsg.dll", true), ("wininet.dll", true), ("winhttp.dll", true), ("ntdll.dll", false)] {
        unsafe {
            let name = crate::wide(dll);
            let m = if load { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_SEARCH_SYSTEM32) } else { GetModuleHandleW(name.as_ptr()) };
            if m.is_null() { continue; }
            let inner = if code >> 16 == 0x8007 { code & 0xFFFF } else { code };
            let r = ask(FORMAT_MESSAGE_FROM_HMODULE, m, code).or_else(|| ask(FORMAT_MESSAGE_FROM_HMODULE, m, inner));
            if load { windows_sys::Win32::Foundation::FreeLibrary(m); }
            if r.is_some() { return r; }
        }
    }
    None
}
