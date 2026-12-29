//! What stays on this PC. All of it is locked to this Windows account, because it describes a company's network.
use crate::{inventory::{Inventory, Knowns}, rules::Rules};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Keep { pub tenant: String, pub rules: Option<PathBuf>, pub known: Knowns, /** Doesn't open saved plan files, so Terraform isn't missed. */ pub no_plans: bool, pub repos: Vec<crate::repos::Repo>, pub stores: Vec<crate::drift::Store>, /** The model to ask, if it's been turned on. A key here is locked with the rest. */ pub ai: crate::ask::Ai }
fn place() -> Option<PathBuf> { Some(match std::env::var_os("RUNECLOUD_SETTINGS") { Some(p) => p.into(), None => PathBuf::from(std::env::var_os("APPDATA")?).join("Rune Systems").join("RuneCloud") }) }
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
pub fn inventory() -> Result<Option<Inventory>, String> { load("inventory.dat") } pub fn keep_inventory(v: &Inventory) -> Result<(), String> { save("inventory.dat", v) }
pub fn forget() -> Result<(), String> { let Some(p) = place() else { return Ok(()) }; match std::fs::remove_file(p.join("inventory.dat")) { Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("It couldn't be deleted: {e}")), _ => Ok(()) } }
