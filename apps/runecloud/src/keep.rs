//! What stays on this PC. All of it is locked to this Windows account, because it describes a company's network.
use crate::{inventory::{Inventory, Knowns}, rules::Rules};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{path::{Path, PathBuf}, ptr::{null, null_mut}, sync::{Mutex, atomic::{AtomicU64, Ordering}}};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*, System::Registry::*};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Keep { pub tenant: String, pub rules: Option<PathBuf>, pub known: Knowns, /** Doesn't open saved plan files, so Terraform isn't missed. */ pub no_plans: bool, pub repos: Vec<crate::repos::Repo>, pub stores: Vec<crate::drift::Store>, /** The model to ask, if it's been turned on. A key here is locked with the rest. */ pub ai: crate::ask::Ai, pub watch: crate::watch::Wish, /** More boards to look for tasks on. */ pub boards: Vec<crate::repos::Repo>, /** May open draft pull requests and comment on tasks. */ pub propose: bool, /** Has a terminal along the bottom. */ pub terminal: bool, /** Who looks after what, by ID. */ pub owners: crate::owners::Said, /** May run an approved change. */ pub run: bool, /** Only runs code someone else approved. */ pub second: bool, /** Parts of Azure to look at by themselves, and the one that's on. */ pub focuses: Vec<crate::focus::Focus>, pub focus: Option<String>, /** What was said about the things on Today. */ pub held: crate::today::Holds, /** Lists the small things by themselves too. */ pub unfold: bool, /** What was picked for a new network design. */ pub wish: Option<crate::design::Wish>, /** The workspace that was asked last, and questions someone wrote. */ pub shop: String, pub asks: Vec<crate::law::Mine>, /** Where the rules of a new firewall will live, and what was decided about the old ones. */ pub home: crate::prune::Home, pub rules_said: crate::prune::Saids, /** Doesn't ask whether there's a newer version. */ pub no_news: bool }
fn place() -> Option<PathBuf> { if crate::demo::on() { return Some(crate::demo::folder()); } Some(match std::env::var_os("RUNECLOUD_SETTINGS") { Some(p) => p.into(), None => match crate::store::place() { Some(p) => p, None => roaming()? } }) }
fn roaming() -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("APPDATA")?).join("Rune Systems").join("RuneCloud")) }
/// The first time the Store's copy opens, it takes the other one's settings along.
pub fn bring_along() -> Result<bool, String> { if crate::demo::on() { return Ok(false); } let (None, Some(to), Some(from)) = (std::env::var_os("RUNECLOUD_SETTINGS"), crate::store::place(), roaming()) else { return Ok(false) }; crate::store::bring(&from, &to).map_err(|e| format!("Your settings from the other copy of RuneCloud couldn't be brought along: {e}")) }
fn blob(b: &[u8]) -> CRYPT_INTEGER_BLOB { CRYPT_INTEGER_BLOB { cbData: b.len() as u32, pbData: b.as_ptr() as _ } }
fn take(ok: i32, o: CRYPT_INTEGER_BLOB) -> Option<Vec<u8>> { if ok == 0 || o.pbData.is_null() { return None; } unsafe { let v = std::slice::from_raw_parts(o.pbData, o.cbData as usize).to_vec(); LocalFree(o.pbData as _); Some(v) } }
fn lock(b: &[u8]) -> Option<Vec<u8>> { let mut o = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() }; let ok = unsafe { CryptProtectData(&blob(b), null(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) }; take(ok, o) }
fn unlock(b: &[u8]) -> Option<Vec<u8>> { let mut o = CRYPT_INTEGER_BLOB { cbData: 0, pbData: null_mut() }; let ok = unsafe { CryptUnprotectData(&blob(b), null_mut(), null(), null(), null(), CRYPTPROTECT_UI_FORBIDDEN, &mut o) }; take(ok, o) }
/// Nothing there is fine. Something there that can't be read is worth saying.
fn load<T: DeserializeOwned>(name: &str) -> Result<Option<T>, String> { let Some(p) = place() else { return Ok(None) }; match std::fs::read(p.join(name)) { Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None), Err(e) => Err(format!("{name} couldn't be read: {e}")), Ok(b) => unlock(&b).and_then(|b| serde_json::from_slice(&b).ok()).map(Some).ok_or(format!("{name} couldn't be opened. It may belong to another Windows account or a newer RuneCloud.")) } }
fn save<T: Serialize>(name: &str, v: &T) -> Result<(), String> { let p = place().ok_or("Windows didn't say where to keep things.")?; let bad = |e: std::io::Error| format!("{name} couldn't be saved: {e}"); std::fs::create_dir_all(&p).map_err(bad)?; let b = lock(&serde_json::to_vec(v).map_err(|e| e.to_string())?).ok_or(format!("Windows couldn't lock {name}, so it wasn't saved."))?; let n = p.join(format!("{name}.new")); std::fs::write(&n, b).and_then(|_| std::fs::rename(&n, p.join(name))).map_err(bad) }
impl Keep {
    pub fn load() -> Result<Self, String> { Ok(load("settings.dat")?.unwrap_or_default()) } pub fn save(&self) -> Result<(), String> { save("settings.dat", self) }
    /// The chosen rules file, then one beside the app, then the built-in ones. A broken file is never quietly skipped.
    pub fn rules(&self) -> Result<Rules, String> { if let Some(p) = &self.rules { return Rules::read(p); } match beside() { Some(p) => Rules::read(&p), None => Ok(Rules::default()) } }
}
pub fn beside() -> Option<PathBuf> { std::env::current_exe().ok()?.parent().map(|p: &Path| p.join("rules.json")).filter(|p| p.is_file()) }
pub fn inventory() -> Result<Option<Inventory>, String> { load("inventory.dat") } pub fn keep_inventory(v: &Inventory) -> Result<(), String> { let n = ticket(); keep_if_newest(v, n) }
/// Saving takes long enough to notice, so it's done in the background. Whoever took the last ticket wins, in whatever order they finish.
static TICKET: AtomicU64 = AtomicU64::new(0); static SAVING: Mutex<()> = Mutex::new(());
pub fn ticket() -> u64 { TICKET.fetch_add(1, Ordering::SeqCst) + 1 }
pub fn keep_if_newest(v: &Inventory, n: u64) -> Result<(), String> { in_turn(n, || save("inventory.dat", v)) }
fn in_turn(n: u64, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> { let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner()); if TICKET.load(Ordering::SeqCst) != n { return Ok(()); } f() }
/// What Watch has noticed and already said.
pub fn log() -> Result<crate::watch::Log, String> { Ok(load("watch.dat")?.unwrap_or_default()) } pub fn keep_log(l: &crate::watch::Log) -> Result<(), String> { save("watch.dat", l) }
pub fn changes() -> Result<Vec<crate::tasks::Entry>, String> { Ok(load("changes.dat")?.unwrap_or_default()) } pub fn keep_changes(l: &Vec<crate::tasks::Entry>) -> Result<(), String> { save("changes.dat", l) }
/// How to get into VMware. The password is only in it if someone ticked the box.
pub fn vmware() -> Result<crate::vmware::Login, String> { Ok(load("vmware.dat")?.unwrap_or_default()) } pub fn keep_vmware(l: &crate::vmware::Login) -> Result<(), String> { save("vmware.dat", l) }
/// How to get into Aria Operations, on the same terms.
pub fn aria() -> Result<crate::vmware::Login, String> { Ok(load("aria.dat")?.unwrap_or_default()) } pub fn keep_aria(l: &crate::vmware::Login) -> Result<(), String> { save("aria.dat", l) }
/// The way in to Microsoft 365. What keeps it signed in is only in it if someone ticked the box.
pub fn office() -> Result<crate::office::Link, String> { Ok(load("office.dat")?.unwrap_or_default()) } pub fn keep_office(l: &crate::office::Link) -> Result<(), String> { save("office.dat", &l.to_keep()) }
/// The migration being planned.
pub fn hyperv() -> Result<(crate::vmware::Login, bool), String> { Ok(load("hyperv.dat")?.unwrap_or_default()) } pub fn keep_hyperv(l: &(crate::vmware::Login, bool)) -> Result<(), String> { save("hyperv.dat", l) }
pub fn across() -> Result<Vec<crate::across::Trek>, String> { Ok(load("across.dat")?.unwrap_or_default()) } pub fn keep_across(l: &[crate::across::Trek]) -> Result<(), String> { save("across.dat", &l) }
/// Designs being built, with how things routed before.
pub fn cutovers() -> Result<Vec<crate::cutover::Build>, String> { Ok(load("cutover.dat")?.unwrap_or_default()) } pub fn keep_cutovers(l: &[crate::cutover::Build]) -> Result<(), String> { save("cutover.dat", &l) }
/// What was said about checks, and how each standard stood day by day, for each tenant.
pub fn comply() -> Result<std::collections::BTreeMap<String, crate::comply::Kept>, String> { Ok(load("comply.dat")?.unwrap_or_default()) } pub fn keep_comply(l: &std::collections::BTreeMap<String, crate::comply::Kept>) -> Result<(), String> { save("comply.dat", l) }
/// Which addresses are for what, and what's held. For each tenant.
pub fn schemes() -> Result<std::collections::BTreeMap<String, crate::scheme::Scheme>, String> { Ok(load("addresses.dat")?.unwrap_or_default()) } pub fn keep_schemes(l: &std::collections::BTreeMap<String, crate::scheme::Scheme>) -> Result<(), String> { save("addresses.dat", l) }
/// Subscriptions being emptied, for each tenant.
pub fn exits() -> Result<std::collections::BTreeMap<String, crate::leave::Exit>, String> { Ok(load("exit.dat")?.unwrap_or_default()) } pub fn keep_exits(l: &std::collections::BTreeMap<String, crate::leave::Exit>) -> Result<(), String> { save("exit.dat", l) }
pub fn prep() -> Result<crate::prep::Kept, String> { Ok(load("prepare.dat")?.unwrap_or_default()) } pub fn keep_prep(l: &crate::prep::Kept) -> Result<(), String> { save("prepare.dat", l) }
pub fn trip() -> Result<Option<crate::migrate::Plan>, String> { Ok(load("migrate.dat")?.flatten()) } pub fn keep_trip(l: &Option<crate::migrate::Plan>) -> Result<(), String> { save("migrate.dat", l) }
/// Who was asked about something unused, and what they said.
pub fn asks() -> Result<Vec<crate::tidy::Ask>, String> { Ok(load("tidy.dat")?.unwrap_or_default()) } pub fn keep_asks(l: &Vec<crate::tidy::Ask>) -> Result<(), String> { save("tidy.dat", l) }
/// Changes to run, and what's needed to plan each one again.
pub fn jobs() -> Result<Vec<crate::exec::Job>, String> { Ok(load("runs.dat")?.unwrap_or_default()) } pub fn keep_jobs(l: &Vec<crate::exec::Job>) -> Result<(), String> { save("runs.dat", l) }
/// Firewalls whose rules were given to RuneCloud. A key is only written if someone chose to keep it.
pub fn firewalls() -> Result<Vec<crate::palo::Held>, String> { Ok(load("firewalls.dat")?.unwrap_or_default()) } pub fn keep_firewalls(l: &[crate::palo::Held]) -> Result<(), String> { save("firewalls.dat", &l.iter().map(crate::palo::Held::to_keep).collect::<Vec<_>>()) }
fn pack_name(id: &str) -> String { format!("run-{}.dat", id.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>()) }
pub fn pack(id: &str) -> Result<crate::exec::Pack, String> { load(&pack_name(id))?.ok_or("The code this was planned from isn't here any more. Plan it again.".into()) } pub fn keep_pack(id: &str, p: &crate::exec::Pack) -> Result<(), String> { save(&pack_name(id), p) } pub fn drop_pack(id: &str) { if let Some(p) = place() { std::fs::remove_file(p.join(pack_name(id))).ok(); } }
/// What a company has set for everyone, by Group Policy. Only an administrator can write there, and it can only make RuneCloud stricter.
pub fn company(name: &str) -> bool { let (mut v, mut n) = (0u32, 4u32); let r = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, wide("Software\\Policies\\Rune Systems\\RuneCloud").as_ptr(), wide(name).as_ptr(), RRF_RT_REG_DWORD, null_mut(), &mut v as *mut u32 as _, &mut n) }; #[cfg(feature = "drive")] if std::env::var("RUNECLOUD_COMPANY").is_ok_and(|x| x.contains(name)) { return true; } r == 0 && v != 0 }
fn put(p: &Path, b: &[u8]) -> Result<(), String> { let bad = |e: std::io::Error| format!("{} couldn't be saved: {e}", p.display()); let b = lock(b).ok_or("Windows couldn't lock it, so it wasn't saved.")?; let n = p.with_extension("new"); std::fs::write(&n, b).and_then(|_| std::fs::rename(&n, p)).map_err(bad) }
/// The days there are, the newest last.
pub fn days() -> Result<Vec<crate::snaps::Day>, String> { Ok(load("snapshots.dat")?.unwrap_or_default()) }
/// Each tenant's days are kept apart, so signing in to another one doesn't write over them.
fn day_file(d: &crate::snaps::Day) -> Option<PathBuf> { use sha2::Digest; let t: String = sha2::Sha256::digest(d.tenant.as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect(); (d.day.len() == 10 && d.day.bytes().all(|b| b.is_ascii_digit() || b == b'-')).then(|| place()).flatten().map(|p| p.join("Snapshots").join(format!("{}-{t}.dat", d.day))) }
/// Keeps today's snapshot, in place of an earlier one from today, and lets go of the ones that have had their time.
pub fn keep_day(s: &crate::snaps::Snap) -> Result<Vec<crate::snaps::Day>, String> {
    let f = day_file(&s.day).ok_or("That isn't a day.")?; std::fs::create_dir_all(f.parent().unwrap()).map_err(|e| e.to_string())?; put(&f, &crate::snaps::pack(s)?)?; let mut d = days()?; d.retain(|x| x.day != s.day.day || x.tenant != s.day.tenant); d.push(s.day.clone()); d.sort_by(|a, b| a.day.cmp(&b.day));
    let mine: Vec<_> = d.iter().filter(|x| x.tenant == s.day.tenant).cloned().collect(); let old = crate::snaps::old(&mine, &s.day.day); for o in mine.iter().filter(|x| old.contains(&x.day)) { if let Some(f) = day_file(o) { std::fs::remove_file(f).ok(); } } d.retain(|x| x.tenant != s.day.tenant || !old.contains(&x.day)); save("snapshots.dat", &d)?; Ok(d)
}
pub fn day(d: &crate::snaps::Day) -> Result<crate::snaps::Snap, String> { let (f, day) = (day_file(d).ok_or("That isn't a day.")?, &d.day); let b = std::fs::read(&f).map_err(|e| format!("The snapshot from {day} couldn't be read: {e}"))?; crate::snaps::unpack(&unlock(&b).ok_or(format!("The snapshot from {day} couldn't be opened. It may belong to another Windows account."))?).map_err(|e| format!("The snapshot from {day} couldn't be opened. {e}")) }
/// Begins both logs, and says a new session has.
pub fn start_logs() -> Result<(), String> { let d = place().ok_or("Windows didn't say where to keep things.")?; let head: crate::logs::Head = load("audit.dat").ok().flatten().unwrap_or_default(); crate::logs::start(d.join("Logs"), head, Box::new(|h| save("audit.dat", h)))?; crate::logs::say(crate::logs::Level::Info, "start", concat!("RuneCloud ", env!("CARGO_PKG_VERSION"))); crate::logs::audit("Opened RuneCloud", concat!("Version ", env!("CARGO_PKG_VERSION")), "Done") }
pub fn forget() -> Result<(), String> { let _one = SAVING.lock().unwrap_or_else(|e| e.into_inner()); ticket(); let Some(p) = place() else { return Ok(()) }; for d in days().unwrap_or_default() { if let Some(f) = day_file(&d) { std::fs::remove_file(f).ok(); } } std::fs::remove_file(p.join("snapshots.dat")).ok(); match std::fs::remove_file(p.join("inventory.dat")) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("It couldn't be deleted: {e}")), _ => Ok(()) } }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
const RUN: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
fn line() -> Option<String> { Some(format!("\"{}\" --quiet", std::env::current_exe().ok()?.display())) }
fn text(key: &str, name: &str) -> Option<String> { let mut b = [0u16; 1024]; let mut n = 2048u32; let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(name).as_ptr(), RRF_RT_REG_SZ, null_mut(), b.as_mut_ptr() as _, &mut n) }; (r == 0).then(|| String::from_utf16_lossy(&b[..(n as usize / 2).saturating_sub(1)])) }
/// Whether this copy starts when Windows does.
pub fn starts_with_windows() -> bool { if crate::demo::on() { return false; } if crate::store::family().is_some() { return crate::store::starts(); } line().is_some() && text(RUN, "RuneCloud") == line() }
pub fn start_with_windows(on: bool) -> bool {
    if crate::demo::on() { return false; }
    if crate::store::family().is_some() { return crate::store::start(on); }
    unsafe { if on { let Some(l) = line() else { return false }; let l = wide(&l); RegSetKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("RuneCloud").as_ptr(), REG_SZ, l.as_ptr() as _, l.len() as u32 * 2) == 0 } else { matches!(RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(RUN).as_ptr(), wide("RuneCloud").as_ptr()), 0 | 2) } }
}
/// The name Windows knows the app by, for notifications.
pub const APP: &str = "RuneSystems.RuneCloud";
/// Puts the app in this person's Start menu. Windows only shows notifications from programs that are there.
pub fn in_start_menu() -> Result<(), String> {
    if crate::demo::on() || crate::store::family().is_some() { return Ok(()); }
    use windows::{Win32::{Storage::EnhancedStorage::PKEY_AppUserModel_ID, System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IPersistFile, STGM_READ, StructuredStorage::PROPVARIANT}, UI::Shell::{IShellLinkW, PropertiesSystem::IPropertyStore, SLGP_RAWPATH, ShellLink}}, core::{HSTRING, Interface}};
    let me = std::env::current_exe().map_err(|e| e.to_string())?; let at = PathBuf::from(std::env::var_os("APPDATA").ok_or("no place for it")?).join("Microsoft\\Windows\\Start Menu\\Programs\\RuneCloud.lnk"); let to = HSTRING::from(at.as_os_str());
    unsafe {
        let up = CoInitializeEx(None, COINIT_APARTMENTTHREADED); let done = (|| -> windows::core::Result<()> {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?; let f: IPersistFile = l.cast()?;
            // One that already leads here is left alone, wherever its settings came from.
            if at.exists() && f.Load(&to, STGM_READ).is_ok() { let mut b = [0u16; 1024]; let same = l.GetPath(&mut b, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32).is_ok() && me.as_os_str().eq_ignore_ascii_case(String::from_utf16_lossy(&b[..b.iter().position(|c| *c == 0).unwrap_or(0)]).as_str()); let id = l.cast::<IPropertyStore>()?.GetValue(&PKEY_AppUserModel_ID).map(|v| v.to_string()).unwrap_or_default(); if same && id == APP { return Ok(()); } }
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)?; l.SetPath(&HSTRING::from(me.as_os_str()))?; l.SetDescription(&HSTRING::from("What's in Azure, what changed, and what a Terraform plan would do"))?;
            let s: IPropertyStore = l.cast()?; s.SetValue(&PKEY_AppUserModel_ID, &PROPVARIANT::from(APP))?; s.Commit()?; l.cast::<IPersistFile>()?.Save(&to, true)
        })(); if up.is_ok() { CoUninitialize(); } done.map_err(|e| e.message())
    }
}
/// A file for the copy that's already open.
pub fn pass_on(p: &Path) { if let Some(d) = place() { std::fs::create_dir_all(&d).ok(); std::fs::write(d.join("open-next.txt"), p.display().to_string()).ok(); } }
pub fn passed_on() -> Option<PathBuf> { let f = place()?.join("open-next.txt"); let s = std::fs::read_to_string(&f).ok()?; std::fs::remove_file(f).ok(); Some(PathBuf::from(s.trim())).filter(|p| p.is_file()) }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn an_old_save_never_lands_on_a_newer_one() { let (a, b) = (ticket(), ticket()); let mut did = vec![]; in_turn(b, || { did.push("new"); Ok(()) }).unwrap(); in_turn(a, || { did.push("old"); Ok(()) }).unwrap(); assert_eq!(did, ["new"]); ticket(); in_turn(b, || { did.push("after it was deleted"); Ok(()) }).unwrap(); assert_eq!(did.len(), 1); }
}
