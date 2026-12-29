//! What the app remembers between runs. The sign-in is locked to this Windows account.
use serde_json::{Value, json};
use std::{path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*, System::Registry::*};

#[derive(Clone, PartialEq, Debug)]
pub struct Keep { pub server: String, pub token: String, pub name: String, /** Windows notifications. */ pub notify: bool, /** Closing the window leaves it by the clock. */ pub stay: bool, /** Ctrl+Alt+H adds something from anywhere. */ pub hotkey: bool, /** Where quick things go. */ pub board: i64 }
impl Default for Keep { fn default() -> Self { Self { server: String::new(), token: String::new(), name: String::new(), notify: true, stay: true, hotkey: true, board: 0 } } }

fn place() -> Option<PathBuf> { Some(match std::env::var_os("RUNEHEARTH_SETTINGS") { Some(p) => p.into(), None => PathBuf::from(std::env::var_os("APPDATA")?).join("Rune Systems").join("RuneHearth") }) }
fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB { CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ } }
fn take(ok: i32, o: CRYPT_INTEGER_BLOB) -> Option<Vec<u8>> { if ok == 0 || o.pbData.is_null() { return None; } unsafe { let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec(); LocalFree(o.pbData as _); Some(v) } }
fn lock(b: &[u8]) -> Option<Vec<u8>> { let mut o = blob(&[]); o.pbData = null_mut(); let ok = unsafe { CryptProtectData(&blob(b), null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) }; take(ok, o) }
fn unlock(b: &[u8]) -> Option<Vec<u8>> { let mut o = blob(&[]); o.pbData = null_mut(); let ok = unsafe { CryptUnprotectData(&blob(b), null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) }; take(ok, o) }
fn hex(b: &[u8]) -> String { b.iter().map(|b| format!("{b:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> { if !s.is_ascii() || !s.len().is_multiple_of(2) { return None; } (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).ok()).collect() }

impl Keep {
    pub fn load() -> Self {
        let mut k = Self::default(); let Some(v) = place().and_then(|p| std::fs::read(p.join("settings.json")).ok()).and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { return k };
        let t = |n: &str| v[n].as_str().unwrap_or("").to_string(); let b = |n: &str| v[n].as_bool().unwrap_or(true); k.server = t("server"); k.name = t("name"); k.notify = b("notify"); k.stay = b("stay"); k.hotkey = b("hotkey"); k.board = v["board"].as_i64().unwrap_or(0);
        k.token = unhex(&t("signin")).and_then(|b| unlock(&b)).and_then(|b| String::from_utf8(b).ok()).unwrap_or_default(); k
    }
    pub fn save(&self) -> Result<(), String> {
        let p = place().ok_or("Windows didn't say where settings go.")?; std::fs::create_dir_all(&p).map_err(|e| format!("Settings couldn't be saved: {e}"))?;
        let t = if self.token.is_empty() { String::new() } else { hex(&lock(self.token.as_bytes()).ok_or("Windows couldn't lock the sign-in, so it wasn't kept.")?) };
        let v = json!({ "server": self.server, "signin": t, "name": self.name, "notify": self.notify, "stay": self.stay, "hotkey": self.hotkey, "board": self.board });
        let new = p.join("settings.new"); std::fs::write(&new, serde_json::to_vec_pretty(&v).unwrap()).and_then(|_| std::fs::rename(&new, p.join("settings.json"))).map_err(|e| format!("Settings couldn't be saved: {e}"))
    }
}

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
fn line() -> Option<String> { Some(format!("\"{}\" --quiet", std::env::current_exe().ok()?.display())) }
fn text(key: &str, name: &str) -> Option<String> { let mut b = [0u16; 1024]; let mut n = 2048u32; let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut n) }; (r == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])) }
/// Whether this copy starts when Windows does.
pub fn starts_with_windows() -> bool { line().is_some() && text(RUN, "RuneHearth") == line() }
pub fn start_with_windows(on: bool) -> bool {
    unsafe { if on { let Some(l) = line() else { return false }; let l = wide(&l); RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("RuneHearth").as_ptr(), REG_SZ, l.as_ptr() as _, l.len() as u32 * 2) == 0 } else { matches!(RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("RuneHearth").as_ptr()), 0 | 2) } }
}
/// The name Windows knows the app by, for notifications.
pub const APP: &str = "RuneSystems.RuneHearth";
/// Puts the app in this person's Start menu. Windows only shows notifications from programs that are there.
pub fn in_start_menu() -> Result<(), String> {
    use windows::{Win32::{Storage::EnhancedStorage::PKEY_AppUserModel_ID, System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ, StructuredStorage::PROPVARIANT}, UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, SLGP_RAWPATH, ShellLink}}, core::{HSTRING, Interface}};
    let me = std::env::current_exe().map_err(|e| e.to_string())?; let at = PathBuf::from(std::env::var_os("APPDATA").ok_or("no place for it")?).join("Microsoft\\Windows\\Start Menu\\Programs\\RuneHearth.lnk"); let to = HSTRING::from(at.as_os_str());
    unsafe {
        let up = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let done = (|| -> windows::core::Result<()> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?; let f: IPersistFile = l.cast()?;
            // One that already leads here is left alone, wherever its settings came from.
            if at.exists() && f.Load(&to, STGM_READ).is_ok() { let mut b = [0u16; 1024]; let same = l.GetPath(&mut b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).is_ok() && me.as_os_str().eq_ignore_ascii_case(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).as_str()); let id = l.cast::<IPropertyStore>()?.GetValue(&PKEY_AppUserModel_ID).map(|v| v.to_string()).unwrap_or_default(); if same && id == APP { return Ok(()); } }
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?; l.SetPath(&HSTRING::from(me.as_os_str()))?; l.SetDescription(&HSTRING::from("What's due at home, the boards and chat"))?;
            let s: IPropertyStore = l.cast()?; s.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(APP))?; s.Commit()?; l.cast::<IPersistFile>()?.Save(&to, true)
        })(); if up.is_ok() { CoUninitialize(); } done.map_err(|e| e.message())
    }
}
/// Whether this person's Windows shows 18:30 rather than 6:30 PM.
pub fn clock24() -> bool { text("Control Panel\\International", "iTime").as_deref() == Some("1") }
pub fn pc_name() -> String { std::env::var("COMPUTERNAME").unwrap_or_else(|_| "Windows PC".into()) }
