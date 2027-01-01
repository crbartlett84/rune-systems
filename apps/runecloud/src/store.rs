//! Running as the Microsoft Store's copy. Windows keeps such a copy's settings in a folder of its own and takes them away with it, and has its own ways to start it and to name it.
use std::{path::{Path, PathBuf}, sync::LazyLock};
use windows::{ApplicationModel::{Activation::ActivationKind, AppInstance, StartupTask, StartupTaskState}, core::HSTRING};
use windows_sys::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;

static FAMILY: LazyLock<Option<String>> = LazyLock::new(|| { let mut b = [0u16; 256]; let mut n = b.len() as u32; (unsafe { GetCurrentPackageFamilyName(&mut n, b.as_mut_ptr()) } == 0 && n > 1).then(|| String::from_utf16_lossy(&b[..n as usize - 1])) });
/// The package's name, when this is a packaged copy.
pub fn family() -> Option<&'static str> { FAMILY.as_deref() }
/// What Windows calls the app. The part after the ! is its ID in Package.appxmanifest.
pub fn identity() -> String { if crate::demo::on() { return format!("{}.Demo", crate::keep::APP); } family().map_or(crate::keep::APP.into(), |f| format!("{f}!RuneCloud")) }
/// Where its settings go. Written by its full path, so File Explorer and a person can find it too.
pub fn place() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Packages").join(family()?).join("LocalState").join("RuneCloud")) }
/// Brings the settings of the copy from the zip along, once. That copy's own stay where they are.
pub fn bring(from: &Path, to: &Path) -> std::io::Result<bool> {
    if to.exists() || !from.is_dir() { return Ok(false); } let half = to.with_extension("coming"); if half.exists() { std::fs::remove_dir_all(&half)?; } copy(from, &half)?; std::fs::rename(&half, to)?; Ok(true)
}
fn copy(from: &Path, to: &Path) -> std::io::Result<()> { std::fs::create_dir_all(to)?; for f in std::fs::read_dir(from)? { let f = f?; let at = to.join(f.file_name()); if f.file_type()?.is_dir() { copy(&f.path(), &at)?; } else if f.path().extension().is_none_or(|e| e != "new") && f.file_name() != "open-next.txt" { std::fs::copy(f.path(), at)?; } } Ok(()) }

/// Off the window's thread, because these wait for Windows.
fn task<T: Send + 'static>(f: impl FnOnce(StartupTask) -> windows::core::Result<T> + Send + 'static) -> Option<T> { std::thread::spawn(move || f(StartupTask::GetAsync(&HSTRING::from("RuneCloud"))?.join()?)).join().ok()?.ok() }
fn on(s: StartupTaskState) -> bool { s == StartupTaskState::Enabled || s == StartupTaskState::EnabledByPolicy }
pub fn starts() -> bool { task(|t| t.State()).is_some_and(on) }
/// Whether it's now as asked. Once a person turned it off in Task Manager, only they can turn it on again.
pub fn start(yes: bool) -> bool { task(move |t| if yes { Ok(on(t.RequestEnableAsync()?.join()?)) } else { t.Disable()?; Ok(!on(t.State()?)) }).unwrap_or(false) }
/// Whether Windows started it at sign-in.
pub fn at_sign_in() -> bool { family().is_some() && AppInstance::GetActivatedEventArgs().and_then(|a| a.Kind()).is_ok_and(|k| k == ActivationKind::StartupTask) }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn settings_come_along_once() {
        let d = std::env::temp_dir().join(format!("runecloud-bring-{}", std::process::id())); let (a, b) = (d.join("a"), d.join("b").join("c")); std::fs::create_dir_all(a.join("Logs")).unwrap(); for (f, t) in [("settings.dat", "1"), ("inventory.dat.new", "half"), ("open-next.txt", "x"), ("Logs/a.log", "2")] { std::fs::write(a.join(f), t).unwrap(); }
        assert!(!bring(&d.join("none"), &b).unwrap()); std::fs::create_dir_all(b.parent().unwrap().join("c.coming")).unwrap(); assert!(bring(&a, &b).unwrap()); assert_eq!(std::fs::read_to_string(b.join("Logs").join("a.log")).unwrap(), "2"); assert!(!b.join("inventory.dat.new").exists() && !b.join("open-next.txt").exists() && a.join("settings.dat").exists());
        std::fs::write(a.join("settings.dat"), "newer").unwrap(); assert!(!bring(&a, &b).unwrap()); assert_eq!(std::fs::read_to_string(b.join("settings.dat")).unwrap(), "1"); std::fs::remove_dir_all(d).ok();
    }
    #[test] fn not_packaged_here() { assert!(family().is_none() && place().is_none() && !at_sign_in()); assert_eq!(identity(), crate::keep::APP); }
}
