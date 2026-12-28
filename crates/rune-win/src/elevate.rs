use crate::{Handle, wide};
use std::{mem::size_of, ptr::{null, null_mut}};
use windows_sys::Win32::{Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation}, System::Threading::{GetCurrentProcess, OpenProcessToken}, UI::Shell::ShellExecuteW};

pub fn is_elevated() -> bool {
    unsafe {
        let mut t = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t) == 0 { return false; }
        let t = Handle(t);
        let (mut e, mut n) = (TOKEN_ELEVATION { TokenIsElevated: 0 }, 0);
        GetTokenInformation(t.0, TokenElevation, &mut e as *mut _ as _, size_of::<TOKEN_ELEVATION>() as u32, &mut n) != 0 && e.TokenIsElevated != 0
    }
}

/// Starts this program again as administrator. Windows shows its own prompt;
/// false means the person said no, and the caller should carry on as it was.
pub fn restart_as_admin() -> bool {
    let Ok(exe) = std::env::current_exe() else { return false };
    let exe = wide(&exe.to_string_lossy());
    unsafe { ShellExecuteW(null_mut(), wide("runas").as_ptr(), exe.as_ptr(), null(), null(), 1) as usize > 32 }
}

/// Opens File Explorer with the file selected.
pub fn show_in_explorer(path: &str) -> bool {
    use std::os::windows::process::CommandExt;
    if path.contains('"') { return false; }
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    std::process::Command::new(format!(r"{root}\explorer.exe")).raw_arg(format!("/select,\"{path}\"")).spawn().is_ok()
}
