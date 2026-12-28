//! One reading of the whole PC. No administrator rights needed.
use crate::{past::{Seen, Sys}, pdh::{Counter, Query}};
use std::{collections::HashMap, mem::{size_of, zeroed}, ptr::null_mut, time::Instant};
use windows_sys::{Wdk::System::SystemInformation::NtQuerySystemInformation, Win32::{NetworkManagement::IpHelper::*, System::ProcessStatus::*}};

/// What only the newest reading knows about a program.
#[derive(Clone, Copy, Debug, Default)]
pub struct Extra { pub threads: u32, pub handles: u32, pub priority: i32, pub paused: bool, pub working: u64, pub private: u64, pub session: u32, pub cpu_time: u64, pub read: f64, pub write: f64 }
struct Raw { pid: u32, parent: u32, name: String, started: u64, time: u64, mem: u64, read: u64, write: u64, x: Extra }
#[derive(Default)]
struct Gpu { of: HashMap<u32, f32>, all: f32 }

pub struct Reader { was: HashMap<(u32, u64), (u64, u64, u64)>, when: Option<Instant>, cores: Vec<[u64; 3]>, net: Option<(u64, u64)>, q: Option<Query>, disk: [Option<Counter>; 4], gpu: Option<Counter>, gpu_mem: Option<Counter>, buf: Vec<u64> }
impl Default for Reader { fn default() -> Self { Self::new() } }
fn ask(class: i32, buf: &mut Vec<u64>) -> usize { let mut need = 0; for _ in 0..8 { let r = unsafe { NtQuerySystemInformation(class, buf.as_mut_ptr() as _, (buf.len() * 8) as u32, &mut need) }; if r == 0xC000_0004u32 as i32 { buf.resize(need as usize / 8 + 16_384, 0); continue; } return if r < 0 { 0 } else { need as usize }; } 0 }

impl Reader {
    pub fn new() -> Self {
        let q = Query::new(); let add = |p: &str| q.as_ref().and_then(|q| q.add(p, true));
        let disk = [add(r"\PhysicalDisk(_Total)\Disk Read Bytes/sec"), add(r"\PhysicalDisk(_Total)\Disk Write Bytes/sec"), add(r"\PhysicalDisk(_Total)\% Idle Time"), add(r"\PhysicalDisk(_Total)\Avg. Disk sec/Transfer")];
        let (gpu, gpu_mem) = (add(r"\GPU Engine(*)\Utilization Percentage"), add(r"\GPU Adapter Memory(*)\Dedicated Usage"));
        let mut r = Reader { was: HashMap::new(), when: None, cores: vec![], net: None, q, disk, gpu, gpu_mem, buf: vec![0; 131_072] }; r.next(); r
    }
    pub fn has_gpu(&self) -> bool { self.gpu.is_some() }
    fn programs(&mut self) -> Vec<Raw> {
        let n = ask(5, &mut self.buf); let mut out = Vec::with_capacity(400); if n == 0 { return out; }
        let base = self.buf.as_ptr() as *const u8; let mut at = 0usize;
        // The 64-bit layout of SYSTEM_PROCESS_INFORMATION, with its threads after it.
        const _: () = assert!(size_of::<usize>() == 8);
        unsafe { loop {
            let p = base.add(at); let r8 = |o: usize| (p.add(o) as *const u64).read(); let r4 = |o: usize| (p.add(o) as *const u32).read();
            let next = r4(0) as usize; let threads = r4(4); let pid = r8(0x50) as u32; let bytes = (p.add(0x38) as *const u16).read() as usize; let name = r8(0x40) as *const u16;
            let paused = threads > 0 && pid > 4 && (0..threads as usize).all(|i| { let t = 0x100 + i * 0x50; r4(t + 0x44) == 5 && r4(t + 0x48) == 5 });
            let name = match pid { 4 => "System".into(), _ if name.is_null() => String::new(), _ => String::from_utf16_lossy(std::slice::from_raw_parts(name, bytes / 2)) };
            if pid != 0 { out.push(Raw { pid, parent: r8(0x58) as u32, name, started: rune_win::unix_ms(r8(0x20)).unwrap_or(0), time: r8(0x28) + r8(0x30), mem: r8(8), read: r8(0xe8), write: r8(0xf0), x: Extra { threads, handles: r4(0x60), priority: r4(0x48) as i32, paused, working: r8(0x90), private: r8(0xc8), session: r4(0x64), cpu_time: r8(0x28) + r8(0x30), read: 0., write: 0. } }); }
            if next == 0 || at + next >= n { break; } at += next;
        } }
        out
    }
    fn cores(&mut self) -> (f32, Box<[u8]>) {
        let mut b = vec![0u64; 6 * 256]; let n = ask(8, &mut b) / 48; let now: Vec<[u64; 3]> = (0..n).map(|i| [b[i * 6], b[i * 6 + 1], b[i * 6 + 2]]).collect();
        // Kernel time includes idle time.
        let used: Vec<(u64, u64)> = if now.len() == self.cores.len() { now.iter().zip(&self.cores).map(|(a, b)| { let d = |i: usize| a[i].saturating_sub(b[i]); let all = d(1) + d(2); (all.saturating_sub(d(0)), all) }).collect() } else { vec![] };
        self.cores = now; let pct = |u: u64, a: u64| if a == 0 { 0. } else { (u as f64 / a as f64 * 100.) as f32 };
        let (u, a) = used.iter().fold((0, 0), |x, y| (x.0 + y.0, x.1 + y.1)); (pct(u, a), used.iter().map(|x| pct(x.0, x.1).round() as u8).collect())
    }
    fn wire(&mut self, secs: f64) -> (f64, f64) { unsafe {
        let mut t = null_mut(); if GetIfTable2(&mut t) != 0 { return (0., 0.); } let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // Real adapters only, or a virtual switch would count everything twice.
        let now = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0).fold((0u64, 0u64), |a, r| (a.0 + r.InOctets, a.1 + r.OutOctets)); FreeMibTable(t as _);
        let d = self.net.map_or((0., 0.), |w| (now.0.saturating_sub(w.0) as f64 / secs, now.1.saturating_sub(w.1) as f64 / secs)); self.net = Some(now); d
    } }
    fn graphics(&self) -> Gpu {
        let (Some(q), Some(c)) = (&self.q, self.gpu) else { return Gpu::default() }; let mut engines: HashMap<String, f32> = HashMap::new(); let mut g = Gpu::default();
        // "pid_123_luid_0x0_0x1_phys_0_eng_3_engtype_3D". As in Task Manager, the busiest engine is the figure.
        q.each(c, |n, v| { let v = v as f32; if let Some((pid, eng)) = n.strip_prefix("pid_").and_then(|r| r.split_once('_')) { if let Ok(pid) = pid.parse() { let m = g.of.entry(pid).or_default(); *m = m.max(v); } *engines.entry(eng.into()).or_default() += v; } });
        g.all = engines.values().copied().fold(0., f32::max).min(100.); g
    }
    pub fn next(&mut self) -> (Sys, Vec<Seen>, Vec<Extra>) {
        let raw = self.programs(); let now = Instant::now(); let secs = self.when.map_or(1., |w| (now - w).as_secs_f64()).max(0.05); self.when = Some(now);
        let (cpu, cores) = self.cores(); let (down, up) = self.wire(secs); if let Some(q) = &self.q { q.collect(); }
        let g = self.graphics(); let val = |c: Option<Counter>| c.and_then(|c| self.q.as_ref()?.value(c)); let mut gpu_mem = 0.; if let (Some(q), Some(c)) = (&self.q, self.gpu_mem) { q.each(c, |_, v| gpu_mem += v); }
        let mut m: PERFORMANCE_INFORMATION = unsafe { zeroed() }; unsafe { K32GetPerformanceInfo(&mut m, size_of::<PERFORMANCE_INFORMATION>() as u32); } let page = m.PageSize as u64;
        let sys = Sys { cpu, used: (m.PhysicalTotal.saturating_sub(m.PhysicalAvailable)) as u64 * page, total: m.PhysicalTotal as u64 * page, commit: m.CommitTotal as u64 * page, limit: m.CommitLimit as u64 * page, cache: m.SystemCache as u64 * page, threads: m.ThreadCount, handles: m.HandleCount, read: val(self.disk[0]).unwrap_or(0.), write: val(self.disk[1]).unwrap_or(0.), busy: val(self.disk[2]).map_or(0., |i| (100. - i).clamp(0., 100.) as f32), wait: val(self.disk[3]).map_or(0., |s| (s * 1000.) as f32), down, up, gpu: g.all, gpu_mem: gpu_mem as u64, cores };
        let n = self.cores.len().max(1) as f64; let mut was = HashMap::with_capacity(raw.len()); let (mut seen, mut extra) = (Vec::with_capacity(raw.len()), Vec::with_capacity(raw.len()));
        for r in raw {
            let k = (r.pid, r.started); let old = self.was.get(&k).copied().unwrap_or((r.time, r.read, r.write)); was.insert(k, (r.time, r.read, r.write));
            let (rd, wr) = (r.read.saturating_sub(old.1) as f64 / secs, r.write.saturating_sub(old.2) as f64 / secs);
            extra.push(Extra { read: rd, write: wr, ..r.x });
            seen.push(Seen { pid: r.pid, parent: r.parent, name: r.name, started: r.started, cpu: (r.time.saturating_sub(old.0) as f64 / 1e7 / secs / n * 100.) as f32, mem: r.mem, io: rd + wr, gpu: g.of.get(&r.pid).copied().unwrap_or(0.) });
        }
        self.was = was; (sys, seen, extra)
    }
}
