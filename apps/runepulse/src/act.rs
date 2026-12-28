//! Doing things to programs, services and what starts with Windows.
use std::{ffi::c_void, mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, System::{ProcessStatus::*, Registry::*, RestartManager::*, Services::*, Threading::*}};

#[link(name = "ntdll")]
unsafe extern "system" { fn NtSuspendProcess(h: HANDLE) -> i32; fn NtResumeProcess(h: HANDLE) -> i32; }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn text(w: &[u16]) -> String { String::from_utf16_lossy(&w[..w.iter().position(|&c| c == 0).unwrap_or(w.len())]) }
unsafe fn at(p: *const u16) -> String { if p.is_null() { return String::new(); } let mut n = 0; unsafe { while *p.add(n) != 0 { n += 1; } String::from_utf16_lossy(std::slice::from_raw_parts(p, n)) } }
fn why(e: u32) -> String { match e { ERROR_ACCESS_DENIED => "Windows refused. Restart RunePulse as administrator and try again; some protected programs can't be changed even then.".into(), ERROR_INVALID_PARAMETER => "It has already closed.".into(), e => rune_win::error::explain(e).unwrap_or_else(|| format!("Windows refused (error {e}).")) } }
fn last() -> String { why(unsafe { GetLastError() }) }

/// Opens a program only if it is still the one that was picked.
fn hold<T>(pid: u32, started: u64, rights: u32, f: impl FnOnce(HANDLE) -> Result<T, String>) -> Result<T, String> {
    if pid <= 4 { return Err("That's Windows itself.".into()); }
    unsafe {
        let h = OpenProcess(rights | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid); if h.is_null() { return Err(last()); }
        let mut t: [FILETIME; 4] = zeroed(); let [a, b, c, d] = &mut t; let ok = GetProcessTimes(h, a, b, c, d) != 0; let born = rune_win::unix_ms((a.dwHighDateTime as u64) << 32 | a.dwLowDateTime as u64).unwrap_or(0);
        let r = if ok && started != 0 && born != started { Err("It has already closed.".into()) } else { f(h) }; CloseHandle(h); r
    }
}
pub fn pause(pid: u32, started: u64, on: bool) -> Result<(), String> { hold(pid, started, PROCESS_SUSPEND_RESUME, |h| if unsafe { if on { NtSuspendProcess(h) } else { NtResumeProcess(h) } } < 0 { Err("Windows refused.".into()) } else { Ok(()) }) }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Rank { Low, Normal, High }
pub fn rank(pid: u32, started: u64, r: Rank) -> Result<(), String> { hold(pid, started, PROCESS_SET_INFORMATION, |h| if unsafe { SetPriorityClass(h, match r { Rank::Low => BELOW_NORMAL_PRIORITY_CLASS, Rank::Normal => NORMAL_PRIORITY_CLASS, Rank::High => ABOVE_NORMAL_PRIORITY_CLASS }) } == 0 { Err(last()) } else { Ok(()) }) }
/// Windows' own efficiency mode: slower, cooler cores and the back of the queue.
pub fn gentle(pid: u32, started: u64, on: bool) -> Result<(), String> { hold(pid, started, PROCESS_SET_INFORMATION, |h| unsafe {
    let s = PROCESS_POWER_THROTTLING_STATE { Version: 1, ControlMask: if on { 1 } else { 0 }, StateMask: if on { 1 } else { 0 } };
    if SetProcessInformation(h, ProcessPowerThrottling, &s as *const _ as *const c_void, size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32) == 0 { return Err(last()); }
    if SetPriorityClass(h, if on { IDLE_PRIORITY_CLASS } else { NORMAL_PRIORITY_CLASS }) == 0 { return Err(last()); } Ok(())
}) }
/// Every file a program has loaded to run.
pub fn loaded(pid: u32) -> Result<Vec<String>, String> { unsafe {
    let h = OpenProcess(PROCESS_QUERY_INFORMATION | PROCESS_VM_READ, 0, pid); if h.is_null() { return Err(last()); }
    let mut m = vec![null_mut(); 1024]; let mut need = 0; let ok = K32EnumProcessModulesEx(h, m.as_mut_ptr(), (m.len() * 8) as u32, &mut need, LIST_MODULES_ALL) != 0; if ok && need as usize > m.len() * 8 { m.resize(need as usize / 8 + 16, null_mut()); K32EnumProcessModulesEx(h, m.as_mut_ptr(), (m.len() * 8) as u32, &mut need, LIST_MODULES_ALL); }
    let r = if !ok { Err(last()) } else { let mut v = vec![]; for x in m.iter().take(need as usize / 8) { let mut b = vec![0u16; 32768]; let n = K32GetModuleFileNameExW(h, *x, b.as_mut_ptr(), b.len() as u32); if n > 0 { v.push(String::from_utf16_lossy(&b[..n as usize])); } } v.dedup(); Ok(v) }; CloseHandle(h); r
} }
/// Who has a file open. Windows' own answer, the one installers use.
pub fn holders(files: &[String]) -> Result<Vec<(u32, String)>, String> { unsafe {
    let mut s = 0; let mut key = [0u16; 64]; let e = RmStartSession(&mut s, 0, key.as_mut_ptr()); if e != 0 { return Err(why(e)); }
    let w: Vec<Vec<u16>> = files.iter().map(|f| wide(f)).collect(); let p: Vec<*const u16> = w.iter().map(|x| x.as_ptr()).collect(); let e = RmRegisterResources(s, p.len() as u32, p.as_ptr(), 0, null(), 0, null());
    let mut out = vec![]; let mut r = e;
    if e == 0 { let mut room = 32u32; for _ in 0..6 { let mut b: Vec<RM_PROCESS_INFO> = vec![zeroed(); room as usize]; let (mut need, mut n, mut boot) = (0, room, 0); r = RmGetList(s, &mut need, &mut n, b.as_mut_ptr(), &mut boot); if r == ERROR_MORE_DATA { room = need + 16; continue; } if r == 0 { out = b[..n as usize].iter().map(|i| (i.Process.dwProcessId, text(&i.strAppName))).collect(); } break; } }
    RmEndSession(s); if r != 0 { Err(why(r)) } else { Ok(out) }
} }

#[derive(Clone, Debug, PartialEq)]
pub struct Service { pub id: String, pub name: String, pub running: bool, /** Changing over right now. */ pub moving: bool, pub pid: u32, pub start: &'static str, pub can_stop: bool }
pub fn services() -> Vec<Service> { unsafe {
    let mut out = vec![]; let m = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE); if m.is_null() { return out; } let mut resume = 0;
    loop {
        let mut b = vec![0u64; 32 * 1024]; let (mut need, mut n) = (0, 0); let ok = EnumServicesStatusExW(m, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_STATE_ALL, b.as_mut_ptr() as _, (b.len() * 8) as u32, &mut need, &mut n, &mut resume, null());
        for r in std::slice::from_raw_parts(b.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, n as usize) {
            let st = &r.ServiceStatusProcess; let mut start = "";
            let s = OpenServiceW(m, r.lpServiceName, SERVICE_QUERY_CONFIG); if !s.is_null() { let mut c = vec![0u64; 1024]; let mut need = 0; if QueryServiceConfigW(s, c.as_mut_ptr() as _, 8192, &mut need) != 0 { let t = (*(c.as_ptr() as *const QUERY_SERVICE_CONFIGW)).dwStartType; start = match t { SERVICE_AUTO_START => "With Windows", SERVICE_DEMAND_START => "When needed", SERVICE_DISABLED => "Disabled", _ => "" }; } CloseServiceHandle(s); }
            out.push(Service { id: at(r.lpServiceName), name: at(r.lpDisplayName), running: st.dwCurrentState == SERVICE_RUNNING, moving: !matches!(st.dwCurrentState, SERVICE_RUNNING | SERVICE_STOPPED | SERVICE_PAUSED), pid: st.dwProcessId, start, can_stop: st.dwControlsAccepted & SERVICE_ACCEPT_STOP != 0 });
        }
        if ok != 0 || n == 0 || resume == 0 { break; }
    }
    CloseServiceHandle(m); out.sort_by_key(|s| s.name.to_lowercase()); out
} }
pub fn set_service(id: &str, run: bool) -> Result<(), String> { unsafe {
    let m = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT); if m.is_null() { return Err(last()); } let s = OpenServiceW(m, wide(id).as_ptr(), if run { SERVICE_START } else { SERVICE_STOP });
    let r = if s.is_null() { Err(last()) } else { let mut st: SERVICE_STATUS = zeroed(); let ok = if run { StartServiceW(s, 0, null()) } else { ControlService(s, SERVICE_CONTROL_STOP, &mut st) }; let r = if ok == 0 { Err(match GetLastError() { ERROR_DEPENDENT_SERVICES_RUNNING => "Other running services depend on it, so stop those first.".into(), e => why(e) }) } else { Ok(()) }; CloseServiceHandle(s); r }; CloseServiceHandle(m); r
} }

#[derive(Clone, Debug, PartialEq)]
pub struct Boot { pub name: String, pub command: String, pub on: bool, /** Set for everyone, so changing it takes an administrator. */ pub everyone: bool, list: &'static str }
const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run"; const RUN32: &str = r"Software\WOW6432Node\Microsoft\Windows\CurrentVersion\Run"; const SWITCH: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\";
fn root(everyone: bool) -> HKEY { if everyone { HKEY_LOCAL_MACHINE } else { HKEY_CURRENT_USER } }
fn values(root: HKEY, key: &str) -> Vec<(String, u32, Vec<u8>)> { unsafe {
    let mut k = null_mut(); if RegOpenKeyExW(root, wide(key).as_ptr(), 0, KEY_READ, &mut k) != 0 { return vec![]; } let mut out = vec![];
    for i in 0.. { let mut n = vec![0u16; 16384]; let mut nl = n.len() as u32; let mut d = vec![0u8; 65536]; let mut dl = d.len() as u32; let mut t = 0; let e = RegEnumValueW(k, i, n.as_mut_ptr(), &mut nl, null(), &mut t, d.as_mut_ptr(), &mut dl); if e == ERROR_NO_MORE_ITEMS { break; } if e != 0 { if e == ERROR_MORE_DATA { continue; } break; } d.truncate(dl as usize); out.push((String::from_utf16_lossy(&n[..nl as usize]), t, d)); }
    RegCloseKey(k); out
} }
/// What starts when you sign in: the registry lists and the Startup folders. The same switches as Task Manager.
pub fn boots() -> Vec<Boot> {
    let mut out = vec![]; let off = |everyone: bool, list: &str, name: &str| values(root(everyone), &format!("{SWITCH}{list}")).iter().any(|v| v.0.eq_ignore_ascii_case(name) && v.2.first().is_some_and(|b| b & 1 == 1));
    for (everyone, key, list) in [(false, RUN, "Run"), (true, RUN, "Run"), (true, RUN32, "Run32")] { for (name, t, d) in values(root(everyone), key) { if (t != REG_SZ && t != REG_EXPAND_SZ) || name.is_empty() { continue; } let w: Vec<u16> = d.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect(); out.push(Boot { on: !off(everyone, list, &name), name, command: text(&w), everyone, list }); } }
    for (everyone, var) in [(false, "APPDATA"), (true, "ProgramData")] { let Some(d) = std::env::var_os(var) else { continue }; for f in std::fs::read_dir(std::path::Path::new(&d).join(r"Microsoft\Windows\Start Menu\Programs\Startup")).into_iter().flatten().flatten() { let name = f.file_name().to_string_lossy().into_owned(); if name.eq_ignore_ascii_case("desktop.ini") { continue; } out.push(Boot { on: !off(everyone, "StartupFolder", &name), name, command: f.path().display().to_string(), everyone, list: "StartupFolder" }); } }
    out.sort_by_key(|b| b.name.to_lowercase()); out
}
pub fn set_boot(b: &Boot, on: bool) -> Result<(), String> { unsafe {
    let mut k = null_mut(); let e = RegCreateKeyExW(root(b.everyone), wide(&format!("{SWITCH}{}", b.list)).as_ptr(), 0, null(), 0, KEY_SET_VALUE, null(), &mut k, null_mut()); if e != 0 { return Err(why(e)); }
    let mut d = [0u8; 12]; d[0] = if on { 2 } else { 3 }; if !on { let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) * 10_000 + 116_444_736_000_000_000).to_le_bytes(); d[4..].copy_from_slice(&t); }
    let e = RegSetValueExW(k, wide(&b.name).as_ptr(), 0, REG_BINARY, d.as_ptr(), 12); RegCloseKey(k); if e != 0 { Err(why(e)) } else { Ok(()) }
} }
