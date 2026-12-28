use crate::{Handle, text, unix_ms, wide};
use std::{collections::HashMap, mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Wdk::System::SystemInformation::NtQuerySystemInformation;
use windows_sys::Win32::{
    Foundation::*, Security::*, Storage::FileSystem::*,
    System::Threading::*,
};

#[derive(Clone, Debug)]
pub struct Listed { pub pid: u32, pub parent: u32, pub name: String, pub started: Option<u64> }

/// Every process, straight from the kernel's list. Unlike opening each one, this
/// gives a start time even for processes that belong to Windows.
pub fn list() -> HashMap<u32, Listed> {
    let mut out = HashMap::new();
    let mut need = 512 * 1024u32;
    for _ in 0..8 {
        let mut buf = vec![0u64; need as usize / 8 + 1];
        let r = unsafe { NtQuerySystemInformation(5, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut need) };
        if r == STATUS_INFO_LENGTH_MISMATCH { need += 64 * 1024; continue; }
        if r < 0 { return out; }
        let base = buf.as_ptr() as *const u8;
        let mut at = 0usize;
        // The 64-bit layout of SYSTEM_PROCESS_INFORMATION.
        const _: () = assert!(size_of::<usize>() == 8);
        unsafe {
            loop {
                let p = base.add(at);
                let next = (p as *const u32).read() as usize;
                let created = (p.add(0x20) as *const u64).read();
                let bytes = (p.add(0x38) as *const u16).read() as usize;
                let name = (p.add(0x40) as *const *const u16).read();
                let pid = (p.add(0x50) as *const usize).read() as u32;
                let parent = (p.add(0x58) as *const usize).read() as u32;
                let name = match pid { 0 => "System Idle Process".into(), 4 => "System".into(), _ if name.is_null() => String::new(), _ => String::from_utf16_lossy(std::slice::from_raw_parts(name, bytes / 2)) };
                out.insert(pid, Listed { pid, parent, name, started: unix_ms(created) });
                if next == 0 { break; }
                at += next;
            }
        }
        return out;
    }
    out
}

/// The program file behind a PID without opening it, so it works for Windows'
/// own services too. The kernel answers with a device path; this gives a normal one.
fn path_from_kernel(pid: u32) -> Option<String> {
    #[repr(C)] struct Ask { pid: usize, bytes: u16, max: u16, text: *mut u16 }
    let mut name = vec![0u16; 1024];
    let mut a = Ask { pid: pid as usize, bytes: 0, max: 2048, text: name.as_mut_ptr() };
    if unsafe { NtQuerySystemInformation(88, &mut a as *mut _ as _, size_of::<Ask>() as u32, null_mut()) } < 0 || a.bytes == 0 { return None; }
    let device = String::from_utf16_lossy(&name[..a.bytes as usize / 2]);
    for letter in b'A'..=b'Z' {
        let drive = format!("{}:", letter as char);
        let mut to = [0u16; 512];
        if unsafe { QueryDosDeviceW(wide(&drive).as_ptr(), to.as_mut_ptr(), 512) } == 0 { continue; }
        if let Some(rest) = device.strip_prefix(&text(&to)).filter(|r| r.starts_with('\\')) { return Some(drive + rest); }
    }
    None
}

fn open(pid: u32) -> Option<Handle> {
    if pid == 0 { return None; }
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    (!h.is_null()).then_some(Handle(h))
}

fn started_of(h: &Handle) -> Option<u64> {
    unsafe {
        let (mut c, mut e, mut k, mut u): (FILETIME, FILETIME, FILETIME, FILETIME) = (zeroed(), zeroed(), zeroed(), zeroed());
        if GetProcessTimes(h.0, &mut c, &mut e, &mut k, &mut u) == 0 { return None; }
        unix_ms((c.dwHighDateTime as u64) << 32 | c.dwLowDateTime as u64)
    }
}
#[derive(Clone, Debug, Default)]
pub struct Details { pub started: Option<u64>, pub path: Option<String>, pub user: Option<String>, pub command: Option<String>, pub description: Option<String>, pub company: Option<String> }

/// What Windows will say about a process. Protected ones leave blanks.
pub fn details(pid: u32) -> Details {
    let handle = open(pid);
    let path = handle.as_ref().and_then(path_of).or_else(|| path_from_kernel(pid));
    let (description, company) = path.as_deref().map(version_info).unwrap_or_default();
    let h = handle.as_ref();
    Details { started: h.and_then(started_of), user: h.and_then(user_of), command: h.and_then(command_of), path, description, company }
}

fn path_of(h: &Handle) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut n = buf.len() as u32;
    (unsafe { QueryFullProcessImageNameW(h.0, 0, buf.as_mut_ptr(), &mut n) } != 0).then(|| String::from_utf16_lossy(&buf[..n as usize]))
}

fn user_of(h: &Handle) -> Option<String> {
    unsafe {
        let mut t = null_mut();
        if OpenProcessToken(h.0, TOKEN_QUERY, &mut t) == 0 { return None; }
        let t = Handle(t);
        let (mut buf, mut n) = (vec![0u64; 64], 0);
        if GetTokenInformation(t.0, TokenUser, buf.as_mut_ptr() as _, 512, &mut n) == 0 { return None; }
        let sid = (*(buf.as_ptr() as *const TOKEN_USER)).User.Sid;
        let (mut name, mut domain) = ([0u16; 257], [0u16; 257]);
        let (mut a, mut b, mut kind) = (257, 257, 0);
        if LookupAccountSidW(null(), sid, name.as_mut_ptr(), &mut a, domain.as_mut_ptr(), &mut b, &mut kind) == 0 { return None; }
        let (d, u) = (text(&domain), text(&name));
        Some(if d.is_empty() { u } else { format!("{d}\\{u}") })
    }
}

fn command_of(h: &Handle) -> Option<String> {
    // ProcessCommandLineInformation: a counted string followed by its text.
    #[repr(C)] struct Counted { bytes: u16, _max: u16, text: *const u16 }
    unsafe {
        let mut need = 0;
        windows_sys::Wdk::System::Threading::NtQueryInformationProcess(h.0, 60, null_mut(), 0, &mut need);
        if need == 0 || need > 1 << 20 { return None; }
        let mut buf = vec![0u64; need as usize / 8 + 2];
        if windows_sys::Wdk::System::Threading::NtQueryInformationProcess(h.0, 60, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut need) < 0 { return None; }
        let c = &*(buf.as_ptr() as *const Counted);
        if c.text.is_null() || c.bytes == 0 { return None; }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(c.text, c.bytes as usize / 2)).trim().to_string())
    }
}

/// (description, company) from the program file's own version details.
pub fn version_info(path: &str) -> (Option<String>, Option<String>) {
    unsafe {
        let p = wide(path);
        let mut z = 0;
        let n = GetFileVersionInfoSizeW(p.as_ptr(), &mut z);
        if n == 0 { return (None, None); }
        let mut buf = vec![0u8; n as usize];
        if GetFileVersionInfoW(p.as_ptr(), 0, n, buf.as_mut_ptr() as _) == 0 { return (None, None); }
        let ask = |key: &str| -> Option<(*const u16, usize)> {
            let (mut out, mut len) = (null_mut(), 0);
            (VerQueryValueW(buf.as_ptr() as _, wide(key).as_ptr(), &mut out, &mut len) != 0 && len > 0).then_some((out as *const u16, len as usize))
        };
        let mut langs = vec![];
        if let Some((t, bytes)) = ask("\\VarFileInfo\\Translation") { for i in 0..bytes / 4 { langs.push(format!("{:04x}{:04x}", t.add(i * 2).read_unaligned(), t.add(i * 2 + 1).read_unaligned())); } }
        langs.push("040904b0".into()); langs.push("040904e4".into());
        let get = |field: &str| langs.iter().find_map(|l| {
            let (t, len) = ask(&format!("\\StringFileInfo\\{l}\\{field}"))?;
            let v = text(&(0..len).map(|i| t.add(i).read_unaligned()).collect::<Vec<_>>()).trim().to_string();
            (!v.is_empty()).then_some(v)
        });
        (get("FileDescription"), get("CompanyName"))
    }
}

/// What launched a process, nearest first. Windows reuses PIDs, so a "parent"
/// that started after its child is somebody else and the chain stops there.
pub fn launched_by(pid: u32, all: &HashMap<u32, Listed>) -> Vec<(u32, String)> {
    let mut out = vec![];
    let mut at = pid;
    let mut born = all.get(&pid).and_then(|p| p.started);
    while out.len() < 12 {
        let Some(parent) = all.get(&at).map(|p| p.parent).filter(|&p| p != 0 && p != at) else { break };
        let Some(row) = all.get(&parent) else { break };
        let pb = row.started;
        if let (Some(c), Some(p)) = (born, pb) && p > c { break; }
        if out.iter().any(|(p, _)| *p == parent) { break; }
        out.push((parent, row.name.clone()));
        at = parent;
        born = pb.or(born);
    }
    out
}

/// Ends a process, but only if it is still the one the person picked.
pub fn end(pid: u32, expected_start: Option<u64>) -> Result<(), String> {
    if pid <= 4 { return Err("Windows itself can't be ended.".into()); }
    unsafe {
        let h = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return Err(if GetLastError() == ERROR_ACCESS_DENIED { "Windows refused. Restart as administrator and try again; some protected programs can't be ended even then.".into() } else { "It has already closed.".into() });
        }
        let h = Handle(h);
        if expected_start.is_some() && started_of(&h) != expected_start { return Err("It has already closed.".into()); }
        if TerminateProcess(h.0, 1) == 0 { return Err("Windows refused to end it.".into()); }
    }
    Ok(())
}
