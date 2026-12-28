//! Watches Windows in the background and hands the window a finished picture.
use crate::{model::*, net};
use rune_win::{process, service, sign::{self, Signature}};
use std::{collections::{HashMap, HashSet}, net::IpAddr, sync::{Arc, Condvar, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}, thread, time::{Duration, Instant}};

/// How often the tables are read. Faster than the screen updates, so a
/// connection that lives for half a second is still caught.
const LOOK: Duration = Duration::from_millis(250);

#[derive(Clone, Default)]
pub struct Picture {
    pub at: u64,
    pub flows: Vec<Endpoint>,
    pub history: Arc<Vec<Endpoint>>,
    pub names: Arc<HashMap<IpAddr, String>>,
    pub trust: Arc<HashMap<String, Trust>>,
    /// Bytes a second through the network adapters: (down, up).
    pub speed: (u64, u64),
    pub processes: usize,
}
impl Picture {
    pub fn trust_of(&self, p: &Proc) -> Trust {
        match &p.path {
            Some(path) => self.trust.get(path).cloned().unwrap_or(Trust::Checking),
            None if p.pid <= 4 || matches!(p.name.as_str(), "Registry" | "Memory Compression" | "Secure System") => Trust::Windows,
            None => Trust::Unreadable,
        }
    }
    pub fn host(&self, ip: IpAddr) -> Option<&str> { self.names.get(&ip).map(String::as_str) }
}

pub struct Engine {
    picture: Mutex<Picture>,
    generation: AtomicU64,
    pub every_ms: AtomicU64,
    pub resolve: AtomicBool,
    clear: AtomicBool,
    names: Mutex<HashMap<IpAddr, String>>,
    names_changed: AtomicBool,
    ask_names: Queue<IpAddr>,
    trust: Mutex<HashMap<String, Trust>>,
    trust_changed: AtomicBool,
    ask_trust: Queue<String>,
}

struct Queue<T> { list: Mutex<(Vec<T>, HashSet<T>)>, ready: Condvar }
impl<T: Clone + Eq + std::hash::Hash> Queue<T> {
    fn new() -> Self { Self { list: Mutex::new((vec![], HashSet::new())), ready: Condvar::new() } }
    /// Each item is only ever queued once.
    fn ask(&self, item: T) { let mut l = self.list.lock().unwrap(); if l.1.insert(item.clone()) { l.0.push(item); self.ready.notify_one(); } }
    fn next(&self) -> T { let mut l = self.list.lock().unwrap(); loop { if let Some(i) = l.0.pop() { return i; } l = self.ready.wait(l).unwrap(); } }
}

pub fn now_ms() -> u64 { std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64) }

pub fn trust_of_file(path: &str) -> Trust {
    match sign::check(path) {
        Signature::Signed(s) => Trust::Signed(s),
        Signature::Bad(s) => Trust::Bad(s),
        Signature::Unreadable => Trust::Unreadable,
        Signature::Unsigned if store_app(path) => Trust::StorePackage,
        Signature::Unsigned => Trust::Unsigned,
    }
}
fn store_app(path: &str) -> bool {
    let root = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    path.to_lowercase().starts_with(&format!(r"{}\windowsapps\", root.to_lowercase()))
}

/// The full facts about a process, gathered once when it first appears.
pub fn describe(pid: u32, all: &HashMap<u32, process::Listed>, services: &HashMap<u32, Vec<(String, String)>>) -> Proc {
    let d = process::details(pid);
    Proc {
        pid,
        name: if pid == 0 { "No longer owned".into() } else { all.get(&pid).map(|p| p.name.clone()).or_else(|| d.path.as_deref().and_then(|p| p.rsplit('\\').next()).map(str::to_string)).unwrap_or_else(|| "Already closed".into()) },
        started: all.get(&pid).and_then(|p| p.started).or(d.started), path: d.path, description: d.description, company: d.company, user: d.user, command: d.command,
        launched_by: process::launched_by(pid, all),
        services: services.get(&pid).map(|v| v.iter().map(|(_, n)| n.clone()).collect()).unwrap_or_default(),
    }
}

impl Engine {
    pub fn start() -> Arc<Engine> {
        net::start_winsock();
        let e = Arc::new(Engine {
            picture: Default::default(), generation: AtomicU64::new(0), every_ms: AtomicU64::new(1000), resolve: AtomicBool::new(true), clear: AtomicBool::new(false),
            names: Default::default(), names_changed: AtomicBool::new(false), ask_names: Queue::new(), trust: Default::default(), trust_changed: AtomicBool::new(false), ask_trust: Queue::new(),
        });
        let w = e.clone();
        thread::Builder::new().name("watch".into()).spawn(move || w.watch()).unwrap();
        for _ in 0..4 {
            let w = e.clone();
            thread::Builder::new().name("names".into()).spawn(move || loop {
                let ip = w.ask_names.next();
                if !w.resolve.load(Relaxed) { continue; }
                if let Some(n) = net::reverse(ip) { w.names.lock().unwrap().entry(ip).or_insert(n); w.names_changed.store(true, Relaxed); }
            }).unwrap();
        }
        for _ in 0..2 {
            let w = e.clone();
            thread::Builder::new().name("signatures".into()).spawn(move || loop {
                let path = w.ask_trust.next();
                let t = trust_of_file(&path);
                w.trust.lock().unwrap().insert(path, t);
                w.trust_changed.store(true, Relaxed);
            }).unwrap();
        }
        let w = e.clone();
        thread::Builder::new().name("dns cache".into()).spawn(move || loop {
            if w.resolve.load(Relaxed) {
                let found = net::cached_names();
                let mut n = w.names.lock().unwrap();
                for (ip, name) in found { if n.get(&ip) != Some(&name) { n.insert(ip, name); w.names_changed.store(true, Relaxed); } }
            }
            thread::sleep(Duration::from_secs(3));
        }).unwrap();
        e
    }

    pub fn generation(&self) -> u64 { self.generation.load(Relaxed) }
    pub fn picture(&self) -> Picture { self.picture.lock().unwrap().clone() }
    pub fn clear_history(&self) { self.clear.store(true, Relaxed); }

    fn watch(&self) {
        let admin = rune_win::elevate::is_elevated();
        let mut t = Tracker::default();
        let mut all = process::list();
        let mut services = service::by_pid();
        let mut procs: HashMap<u32, Arc<Proc>> = HashMap::new();
        let (mut looked, mut asked) = (Instant::now(), Instant::now());
        let mut shown: Option<Instant> = None;
        let mut counted = Instant::now();
        let mut counting: HashSet<Key> = HashSet::new();
        let mut wire = (Instant::now(), net::adapters());
        let mut history = Arc::new(vec![]);
        let mut history_mark = (0, 0);
        let mut names = Arc::new(HashMap::new());
        let mut trust = Arc::new(HashMap::new());
        loop {
            let began = Instant::now();
            if self.clear.swap(false, Relaxed) { t.clear_history(); shown = None; }
            if asked.elapsed() > Duration::from_secs(5) { services = service::by_pid(); asked = Instant::now(); }
            if looked.elapsed() > Duration::from_secs(1) {
                all = process::list();
                looked = Instant::now();
                // A PID can be handed to a different program. Forget the old one.
                procs.retain(|pid, p| all.contains_key(pid) && (all[pid].started == p.started));
            }
            let known: HashSet<Key> = t.live().map(|e| e.key).collect();
            if let Some(rows) = net::scan(|k| known.contains(k)) {
                if rows.iter().any(|r| r.pid != 0 && !all.contains_key(&r.pid)) { all = process::list(); }
                t.update(rows, now_ms(), |pid| procs.entry(pid).or_insert_with(|| Arc::new(describe(pid, &all, &services))).clone());
            }
            for e in t.live() {
                if let Some(p) = &e.proc.path { self.ask_trust.ask(p.clone()); }
                if let Some(r) = e.key.remote && self.resolve.load(Relaxed) && !r.ip().is_loopback() && !r.ip().is_unspecified() { self.ask_names.ask(r.ip()); }
            }
            let every = self.every_ms.load(Relaxed);
            if shown.is_none_or(|s| s.elapsed().as_millis() as u64 + 40 >= every) {
                if admin {
                    let live: HashSet<Key> = t.live().filter(|e| e.key.proto == Proto::Tcp && e.state == State::Open).map(|e| e.key).collect();
                    counting.retain(|k| live.contains(k));
                    let counts = live.iter().filter_map(|k| { let v = net::traffic(k, counting.insert(*k))?; Some((*k, v)) }).collect();
                    t.count(&counts, counted.elapsed().as_millis() as u64);
                    counted = Instant::now();
                }
                let after = net::adapters();
                let ms = (wire.0.elapsed().as_millis() as u64).max(1);
                let speed = match (wire.1, after) { (Some(a), Some(b)) => (b.0.saturating_sub(a.0) * 1000 / ms, b.1.saturating_sub(a.1) * 1000 / ms), _ => (0, 0) };
                wire = (Instant::now(), after);
                let mark = (t.history().next().map_or(0, |e| e.id), t.history().count());
                if mark != history_mark || shown.is_none() { history = Arc::new(t.history().cloned().collect()); history_mark = mark; }
                if self.names_changed.swap(false, Relaxed) { names = Arc::new(self.names.lock().unwrap().clone()); }
                if self.trust_changed.swap(false, Relaxed) { trust = Arc::new(self.trust.lock().unwrap().clone()); }
                let at = now_ms();
                *self.picture.lock().unwrap() = Picture { at, flows: t.current(at), history: history.clone(), names: names.clone(), trust: trust.clone(), speed, processes: all.len() };
                self.generation.fetch_add(1, Relaxed);
                shown = Some(Instant::now());
            }
            thread::sleep(LOOK.saturating_sub(began.elapsed()).max(Duration::from_millis(20)));
        }
    }
}
