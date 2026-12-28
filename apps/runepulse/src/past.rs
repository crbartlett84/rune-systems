//! The last hour, one second at a time, small enough to keep in memory. And what it means.
use std::collections::{HashMap, VecDeque};

/// A program that ran while we watched. Its place in the list never changes.
#[derive(Clone, Debug)]
pub struct Prog { pub pid: u32, pub parent: u32, pub name: String, /** Milliseconds since 1970, or 0 when Windows won't say. */ pub started: u64, pub ended: Option<i64> }
/// One program in one second: 16 bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row { pub who: u32, /** KB, its own and nobody else's. */ pub mem: u32, /** KB a second, read and written. */ pub io: u32, /** Hundredths of a percent of the whole PC. */ pub cpu: u16, pub gpu: u16 }
#[derive(Clone, Debug, Default)]
pub struct Sys { pub cpu: f32, pub cores: Box<[u8]>, pub used: u64, pub total: u64, pub commit: u64, pub limit: u64, pub cache: u64, pub read: f64, pub write: f64, pub busy: f32, /** Milliseconds a disk request takes. */ pub wait: f32, pub down: f64, pub up: f64, pub gpu: f32, pub gpu_mem: u64, pub threads: u32, pub handles: u32 }
#[derive(Clone, Debug)]
pub struct Tick { pub at: i64, pub sys: Sys, pub rows: Box<[Row]> }
pub struct Past { pub progs: Vec<Prog>, pub ticks: VecDeque<Tick>, live: HashMap<(u32, u64), u32>, pub keep: usize }
/// What a program was using, before it is filed.
pub struct Seen { pub pid: u32, pub parent: u32, pub name: String, pub started: u64, pub cpu: f32, pub mem: u64, pub io: f64, pub gpu: f32 }

impl Default for Past { fn default() -> Self { Past { progs: vec![], ticks: VecDeque::new(), live: HashMap::new(), keep: 3600 } } }
impl Past {
    /// Files one second. Gives back each program's place, in the order given.
    pub fn add(&mut self, at: i64, sys: Sys, seen: Vec<Seen>) -> Vec<u32> {
        let mut now = HashMap::with_capacity(seen.len()); let mut rows = Vec::with_capacity(seen.len());
        for s in seen {
            let k = (s.pid, s.started);
            let who = *self.live.get(&k).unwrap_or(&(self.progs.len() as u32));
            if who as usize == self.progs.len() { self.progs.push(Prog { pid: s.pid, parent: s.parent, name: s.name, started: s.started, ended: None }); }
            now.insert(k, who);
            let pct = |x: f32| (x.clamp(0., 100.) * 100.).round() as u16;
            rows.push(Row { who, mem: (s.mem / 1024).min(u32::MAX as u64) as u32, io: (s.io / 1024.).round().min(u32::MAX as f64) as u32, cpu: pct(s.cpu), gpu: pct(s.gpu) });
        }
        for (k, who) in &self.live { if !now.contains_key(k) { self.progs[*who as usize].ended = Some(at); } }
        self.live = now; let order = rows.iter().map(|r| r.who).collect();
        self.ticks.push_back(Tick { at, sys, rows: rows.into() });
        while self.ticks.len() > self.keep { self.ticks.pop_front(); }
        order
    }
    /// The second nearest to a moment.
    pub fn at(&self, when: i64) -> Option<usize> { if self.ticks.is_empty() { return None; } let i = self.ticks.partition_point(|t| t.at < when).min(self.ticks.len() - 1); Some(if i > 0 && when - self.ticks[i - 1].at < self.ticks[i].at - when { i - 1 } else { i }) }
    /// One program through the last `n` seconds up to `end`. Zero where it wasn't running.
    pub fn of(&self, who: u32, end: usize, n: usize) -> Vec<Row> { let from = (end + 1).saturating_sub(n); self.ticks.range(from..=end.min(self.ticks.len().saturating_sub(1))).map(|t| t.rows.iter().find(|r| r.who == who).copied().unwrap_or(Row { who, mem: 0, io: 0, cpu: 0, gpu: 0 })).collect() }
    /// The rows of a second, with each number averaged over that second and the two before it, so a list doesn't jump about.
    pub fn calm(&self, i: usize) -> Vec<Row> {
        let Some(t) = self.ticks.get(i) else { return vec![] }; let from = i.saturating_sub(2); let mut sum: HashMap<u32, (u32, u64, u32, u32)> = HashMap::new();
        for t in self.ticks.range(from..=i) { for r in &t.rows { let s = sum.entry(r.who).or_default(); s.0 += r.cpu as u32; s.1 += r.io as u64; s.2 += r.gpu as u32; s.3 += 1; } }
        t.rows.iter().map(|r| { let s = sum[&r.who]; Row { cpu: (s.0 / s.3) as u16, io: (s.1 / s.3 as u64) as u32, gpu: (s.2 / s.3) as u16, ..*r } }).collect()
    }
    /// Programs whose memory has only gone up over the last ten minutes, and by how many KB.
    /// Needs five minutes of history, and a climb worth mentioning.
    pub fn climbing(&self) -> HashMap<u32, u32> {
        let n = self.ticks.len().min(600); let mut out = HashMap::new(); if n < 300 { return out; }
        let from = self.ticks.len() - n; let each = n / 6; let mut sums: HashMap<u32, [(u64, u32); 6]> = HashMap::new();
        for (i, t) in self.ticks.range(from..).enumerate() { let b = (i / each).min(5); if i % 5 != 0 { continue; } for r in &t.rows { let s = &mut sums.entry(r.who).or_default()[b]; s.0 += r.mem as u64; s.1 += 1; } }
        for (who, s) in sums { if s.iter().any(|x| x.1 == 0) { continue; } let m = s.map(|x| x.0 / x.1 as u64); let up = m[5].saturating_sub(m[0]); if m.windows(2).all(|w| w[1] as f64 > w[0] as f64 * 1.01) && up > 80 * 1024 { out.insert(who, up as u32); } }
        out
    }
    /// Everything a program started, however far down, itself first.
    pub fn family(&self, who: u32) -> Vec<u32> {
        let mut out = vec![who]; let mut i = 0;
        while i < out.len() { let p = &self.progs[out[i] as usize]; let (pid, born) = (p.pid, p.started); if pid > 4 { for w in self.live.values() { let c = &self.progs[*w as usize]; if c.parent == pid && c.started >= born && !out.contains(w) { out.push(*w); } } } i += 1; }
        out
    }
    /// Its launcher, when that is still the same program and not another that took over the number.
    pub fn parent(&self, who: u32) -> Option<u32> { let c = &self.progs[who as usize]; self.progs.iter().enumerate().rev().find(|(i, p)| *i as u32 != who && p.pid == c.parent && p.pid != 0 && p.started <= c.started && p.ended.is_none_or(|e| e as u64 >= c.started)).map(|x| x.0 as u32) }
    pub fn live(&self, who: u32) -> bool { self.progs[who as usize].ended.is_none() }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood { Calm, Busy, Strained }
pub fn mass(kb: u64) -> String { let k = kb as f64; if k >= 1024. * 1024. { format!("{:.1} GB", k / 1048576.) } else if k >= 10240. { format!("{:.0} MB", k / 1024.) } else if k >= 1024. { format!("{:.1} MB", k / 1024.) } else { format!("{kb} KB") } }
fn nice(n: &str) -> &str { n.strip_suffix(".exe").unwrap_or(n) }
/// One line on how this second is going, and who is behind it.
pub fn verdict(p: &Past, i: usize) -> (Mood, String) {
    let Some(t) = p.ticks.get(i) else { return (Mood::Calm, "Taking the first reading".into()) }; let rows = p.calm(i); let s = &t.sys;
    // Programs that run as many copies are judged together.
    let top = |f: &dyn Fn(&Row) -> u64| { let mut by: HashMap<&str, u64> = HashMap::new(); for r in &rows { *by.entry(&p.progs[r.who as usize].name).or_default() += f(r); } by.into_iter().max_by_key(|x| (x.1, std::cmp::Reverse(x.0))).filter(|x| x.1 > 0) };
    let cpu = p.ticks.range(i.saturating_sub(2)..=i).map(|t| t.sys.cpu).sum::<f32>() / (i - i.saturating_sub(2) + 1) as f32;
    let share = |x: u64| if x < 100 { "under 1%".to_string() } else { format!("{:.0}%", x as f64 / 100.) };
    let full = if s.total > 0 { s.used as f64 / s.total as f64 } else { 0. };
    if full > 0.92 { let who = top(&|r| r.mem as u64).map(|(n, m)| format!(" {} holds the most, {}.", nice(n), mass(m))).unwrap_or_default(); return (Mood::Strained, format!("Memory is nearly full at {:.0}%.{who}", full * 100.)); }
    if s.busy > 85. && s.wait > 25. { let who = top(&|r| r.io as u64).filter(|x| x.1 > 100).map(|(n, m)| format!(" {} is reading and writing the most, {} a second.", nice(n), mass(m))).unwrap_or_default(); return (Mood::Strained, format!("The disk can't keep up. Each request waits {:.0} ms.{who}", s.wait)); }
    if cpu > 50. { let who = top(&|r| r.cpu as u64).map(|(n, m)| format!(" {} is using {} of it.", nice(n), share(m))).unwrap_or_default(); return (if cpu > 85. { Mood::Strained } else { Mood::Busy }, format!("The processor is {} at {cpu:.0}%.{who}", if cpu > 85. { "flat out" } else { "busy" })); }
    if s.gpu > 80. { let who = top(&|r| r.gpu as u64).map(|(n, m)| format!(" {} is using {}.", nice(n), share(m))).unwrap_or_default(); return (Mood::Busy, format!("The graphics card is busy at {:.0}%.{who}", s.gpu)); }
    (Mood::Calm, match top(&|r| r.cpu as u64) { Some((n, m)) if m >= 100 => format!("Nothing is under strain. {} is the busiest, at {} of the processor.", nice(n), share(m)), _ => "Nothing is under strain.".into() })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn seen(pid: u32, started: u64, name: &str, cpu: f32, mb: u64) -> Seen { Seen { pid, parent: 1, name: name.into(), started, cpu, mem: mb << 20, io: 0., gpu: 0. } }
    fn sys(cpu: f32) -> Sys { Sys { cpu, used: 4, total: 10, ..Default::default() } }
    #[test] fn a_reused_number_is_someone_else() {
        let mut p = Past::default(); let a = p.add(1000, sys(1.), vec![seen(7, 100, "a.exe", 1., 1)]); let b = p.add(2000, sys(1.), vec![seen(7, 200, "b.exe", 1., 1)]);
        assert_ne!(a, b); assert_eq!(p.progs[0].ended, Some(2000)); assert!(!p.live(0) && p.live(1));
        assert_eq!(p.of(0, 1, 9).iter().map(|r| r.cpu).collect::<Vec<_>>(), [100, 0]);
    }
    #[test] fn finds_the_nearest_second_and_forgets_old_ones() {
        let mut p = Past { keep: 3, ..Default::default() }; assert_eq!(p.at(5), None); for t in 1..=5 { p.add(t * 1000, sys(t as f32), vec![]); }
        assert_eq!(p.ticks.len(), 3); assert_eq!(p.at(0), Some(0)); assert_eq!(p.at(3400), Some(0)); assert_eq!(p.at(3600), Some(1)); assert_eq!(p.at(99_000), Some(2));
    }
    #[test] fn spots_a_leak_but_not_a_wobble() {
        let mut p = Past::default(); for t in 0..600i64 { p.add(t * 1000, sys(1.), vec![seen(1, 1, "leak.exe", 0., 100 + t as u64 / 2), seen(2, 2, "wobble.exe", 0., 100 + (t as u64 / 60 % 2) * 300), seen(3, 3, "steady.exe", 0., 900), seen(4, 4, "slow.exe", 0., 500 + t as u64 / 60)]); }
        let c = p.climbing(); assert_eq!(c.len(), 1); assert!(c[&0] > 200 * 1024, "{c:?}");
        let mut young = Past::default(); for t in 0..200i64 { young.add(t * 1000, sys(1.), vec![seen(1, 1, "leak.exe", 0., 100 + t as u64 * 5)]); } assert!(young.climbing().is_empty());
    }
    #[test] fn says_who_is_behind_it() {
        let mut p = Past::default(); for t in 1..4 { p.add(t * 1000, sys(95.), vec![seen(1, 1, "big.exe", 40., 1), seen(2, 2, "many.exe", 25., 1), seen(3, 3, "many.exe", 25., 1)]); }
        let (m, s) = verdict(&p, 2); assert_eq!(m, Mood::Strained); assert_eq!(s, "The processor is flat out at 95%. many is using 50% of it.");
        p.add(4000, Sys { used: 95, total: 100, ..sys(1.) }, vec![seen(1, 1, "big.exe", 0., 900)]); assert!(verdict(&p, 3).1.contains("big holds the most, 900 MB"));
    }
    #[test] fn families_ignore_impostors() {
        let mut p = Past::default(); let mk = |pid, parent, started| Seen { pid, parent, name: "x".into(), started, cpu: 0., mem: 0, io: 0., gpu: 0. };
        p.add(1, sys(0.), vec![mk(10, 1, 100), mk(11, 10, 200), mk(12, 11, 300), mk(13, 10, 50)]); assert_eq!({ let mut f = p.family(0); f.sort(); f }, [0, 1, 2], "13 is older than its supposed parent"); assert_eq!(p.parent(1), Some(0)); assert_eq!(p.parent(3), None);
    }
    #[test] fn an_hour_stays_small() { assert_eq!(std::mem::size_of::<Row>(), 16); }
}
