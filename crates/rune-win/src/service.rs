use crate::from_ptr;
use std::{collections::HashMap, mem::size_of, ptr::null};
use windows_sys::Win32::System::Services::*;

/// Running services by the process that hosts them, as (short name, display name).
pub fn by_pid() -> HashMap<u32, Vec<(String, String)>> {
    let mut out: HashMap<u32, Vec<(String, String)>> = HashMap::new();
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT | SC_MANAGER_ENUMERATE_SERVICE);
        if scm.is_null() { return out; }
        let mut resume = 0;
        loop {
            // u64s keep the records aligned.
            let mut buf = vec![0u64; 32 * 1024];
            let (mut need, mut n) = (0, 0);
            let ok = EnumServicesStatusExW(scm, SC_ENUM_PROCESS_INFO, SERVICE_WIN32, SERVICE_ACTIVE, buf.as_mut_ptr() as _, (buf.len() * size_of::<u64>()) as u32, &mut need, &mut n, &mut resume, null());
            let rows = std::slice::from_raw_parts(buf.as_ptr() as *const ENUM_SERVICE_STATUS_PROCESSW, n as usize);
            for r in rows { out.entry(r.ServiceStatusProcess.dwProcessId).or_default().push((from_ptr(r.lpServiceName), from_ptr(r.lpDisplayName))); }
            if ok != 0 || n == 0 || resume == 0 { break; }
        }
        CloseServiceHandle(scm);
    }
    out.remove(&0);
    for v in out.values_mut() { v.sort(); }
    out
}
