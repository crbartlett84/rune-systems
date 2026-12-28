//! Windows' performance counters, the ones Performance Monitor reads.
use std::{collections::HashMap, ptr::{null, null_mut}};
use windows_sys::Win32::System::Performance::*;

fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
const PDH_FMT_NOCAP100: u32 = 0x8000;
const MORE: u32 = 0x8000_07d2;
pub struct Query(PDH_HQUERY);
unsafe impl Send for Query {}
#[derive(Clone, Copy)]
pub struct Counter(PDH_HCOUNTER);
unsafe impl Send for Counter {}
impl Query {
    pub fn new() -> Option<Query> { let mut q = null_mut(); (unsafe { PdhOpenQueryW(null(), 0, &mut q) } == 0).then_some(Query(q)) }
    /// `english` names work on a Windows in any language.
    pub fn add(&self, path: &str, english: bool) -> Option<Counter> { let mut c = null_mut(); let p = wide(path); (unsafe { if english { PdhAddEnglishCounterW(self.0, p.as_ptr(), 0, &mut c) } else { PdhAddCounterW(self.0, p.as_ptr(), 0, &mut c) } } == 0).then_some(Counter(c)) }
    pub fn remove(&self, c: Counter) { unsafe { PdhRemoveCounter(c.0); } }
    pub fn collect(&self) { unsafe { PdhCollectQueryData(self.0); } }
    pub fn value(&self, c: Counter) -> Option<f64> { unsafe { let mut v: PDH_FMT_COUNTERVALUE = std::mem::zeroed(); (PdhGetFormattedCounterValue(c.0, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, null_mut(), &mut v) == 0 && v.CStatus <= 1).then(|| v.Anonymous.doubleValue) } }
    /// A counter with a * in its path: each instance and its value.
    pub fn each(&self, c: Counter, mut f: impl FnMut(&str, f64)) { unsafe {
        let (mut bytes, mut n) = (0, 0); if PdhGetFormattedCounterArrayW(c.0, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, &mut bytes, &mut n, null_mut()) != MORE { return; }
        let mut b = vec![0u64; bytes as usize / 8 + 2]; bytes = (b.len() * 8) as u32; let p = b.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W;
        if PdhGetFormattedCounterArrayW(c.0, PDH_FMT_DOUBLE | PDH_FMT_NOCAP100, &mut bytes, &mut n, p) != 0 { return; }
        for i in std::slice::from_raw_parts(p, n as usize) { if i.FmtValue.CStatus <= 1 && !i.szName.is_null() { let mut l = 0; while *i.szName.add(l) != 0 { l += 1; } f(&String::from_utf16_lossy(std::slice::from_raw_parts(i.szName, l)), i.FmtValue.Anonymous.doubleValue); } }
    } }
}
impl Drop for Query { fn drop(&mut self) { unsafe { PdhCloseQuery(self.0); } } }
fn list(b: &[u16]) -> Vec<String> { b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect() }
/// Every group of counters this PC has. Takes a second or two the first time.
pub fn groups() -> Vec<String> { unsafe { let mut n = 0; if PdhEnumObjectsW(null(), null(), null_mut(), &mut n, PERF_DETAIL_WIZARD, 1) != MORE { return vec![]; } let mut b = vec![0u16; n as usize + 2]; n = b.len() as u32; if PdhEnumObjectsW(null(), null(), b.as_mut_ptr(), &mut n, PERF_DETAIL_WIZARD, 0) != 0 { return vec![]; } let mut v = list(&b); v.sort_by_key(|s| s.to_lowercase()); v.dedup(); v } }
/// A group's counters, and what they can be read for.
pub fn items(group: &str) -> (Vec<String>, Vec<String>) { unsafe {
    let g = wide(group); let (mut a, mut b) = (0, 0); let r = PdhEnumObjectItemsW(null(), null(), g.as_ptr(), null_mut(), &mut a, null_mut(), &mut b, PERF_DETAIL_WIZARD, 0); if r != MORE && r != 0 { return Default::default(); }
    let (mut x, mut y) = (vec![0u16; a as usize + 64], vec![0u16; b as usize + 4096]); (a, b) = (x.len() as u32, y.len() as u32); if PdhEnumObjectItemsW(null(), null(), g.as_ptr(), x.as_mut_ptr(), &mut a, y.as_mut_ptr(), &mut b, PERF_DETAIL_WIZARD, 0) != 0 { return Default::default(); }
    let mut inst = list(&y); inst.sort(); let mut seen: HashMap<String, u32> = HashMap::new(); let inst = inst.into_iter().map(|i| { let n = seen.entry(i.clone()).or_default(); *n += 1; if *n > 1 { format!("{i}#{}", *n - 1) } else { i } }).collect(); let mut c = list(&x); c.sort(); c.dedup(); (c, inst)
} }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Bad { Over(f64), Under(f64), PerCore(f64), Never }
pub struct Known { pub name: &'static str, pub path: &'static str, pub unit: &'static str, pub times: f64, pub means: &'static str, pub bad: Bad }
/// Questions people open Performance Monitor to answer, with the counters that answer them.
pub const SETS: [(&str, &[Known]); 4] = [
    ("Is it the processor?", &[
        Known { name: "Work done", path: r"\Processor Information(_Total)\% Processor Utility", unit: "%", times: 1., means: "How hard the processor is working, extra speed included, so it can pass 100.", bad: Bad::Over(90.) },
        Known { name: "Waiting for a turn", path: r"\System\Processor Queue Length", unit: "threads", times: 1., means: "Work that's ready to run but has to queue. More than two per core means it's overloaded.", bad: Bad::PerCore(2.) },
        Known { name: "Driver time", path: r"\Processor Information(_Total)\% DPC Time", unit: "%", times: 1., means: "Time spent on hardware drivers. High numbers cause stutter and crackling sound.", bad: Bad::Over(10.) },
        Known { name: "Speed", path: r"\Processor Information(_Total)\% Processor Performance", unit: "%", times: 1., means: "Speed next to its rated speed. Well under 100 while busy means it's being held back, often by heat or power saving.", bad: Bad::Never },
    ]),
    ("Is it the disk?", &[
        Known { name: "Read wait", path: r"\PhysicalDisk(_Total)\Avg. Disk sec/Read", unit: "ms", times: 1000., means: "How long each read takes. An SSD should be under 5, a hard drive under 20.", bad: Bad::Over(20.) },
        Known { name: "Write wait", path: r"\PhysicalDisk(_Total)\Avg. Disk sec/Write", unit: "ms", times: 1000., means: "How long each write takes. The same limits apply.", bad: Bad::Over(20.) },
        Known { name: "Queue", path: r"\PhysicalDisk(_Total)\Avg. Disk Queue Length", unit: "requests", times: 1., means: "Requests waiting on average. More than two for each drive means it's falling behind.", bad: Bad::Over(2.) },
        Known { name: "Idle", path: r"\PhysicalDisk(_Total)\% Idle Time", unit: "%", times: 1., means: "Time with nothing to do. Near zero means it never gets a rest.", bad: Bad::Under(15.) },
    ]),
    ("Is it the memory?", &[
        Known { name: "Free to use", path: r"\Memory\Available MBytes", unit: "MB", times: 1., means: "What programs can have straight away. Under 500 and Windows starts juggling.", bad: Bad::Under(500.) },
        Known { name: "Fetched from disk", path: r"\Memory\Pages Input/sec", unit: "a second", times: 1., means: "Memory that had to be read back from the disk. Steadily high means you need more memory.", bad: Bad::Over(1000.) },
        Known { name: "Promised", path: r"\Memory\% Committed Bytes In Use", unit: "%", times: 1., means: "How much of all memory and page file has been handed out. At 100, programs fail.", bad: Bad::Over(90.) },
        Known { name: "Held by drivers", path: r"\Memory\Pool Nonpaged Bytes", unit: "MB", times: 1. / 1048576., means: "Memory drivers hold that can never leave. If it climbs for hours, a driver is leaking.", bad: Bad::Never },
    ]),
    ("Is it the network?", &[
        Known { name: "Sent again", path: r"\TCPv4\Segments Retransmitted/sec", unit: "a second", times: 1., means: "Data that got lost and had to be resent. Steady numbers mean a bad link.", bad: Bad::Over(10.) },
        Known { name: "Failed connections", path: r"\TCPv4\Connection Failures", unit: "since boot", times: 1., means: "Connections that never opened. Watch whether it climbs, not how big it is.", bad: Bad::Never },
        Known { name: "Open connections", path: r"\TCPv4\Connections Established", unit: "open", times: 1., means: "Conversations open right now.", bad: Bad::Never },
        Known { name: "Dropped on arrival", path: r"\IPv4\Datagrams Received Discarded", unit: "since boot", times: 1., means: "Good data this PC threw away, usually because it was too busy.", bad: Bad::Never },
    ]),
];
