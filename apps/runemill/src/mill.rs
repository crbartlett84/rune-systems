//! The mill itself: folders it watches, the queue, and what it remembers between restarts.
use crate::{plan::{self, Engine, plain_name}, preset::*, probe::look, run::{self, Hold}};
use serde::{Deserialize, Serialize};
use std::{collections::{HashMap, HashSet}, fs, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}, thread, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum After { #[default] Keep, Delete }
/// Watch this folder, put the results in that one.
#[derive(Clone, Debug, Default, Serialize, Deserialize)] #[serde(default)]
pub struct Line { pub id: String, pub name: String, pub input: PathBuf, pub output: PathBuf, pub preset: String, pub on: bool, pub after: After }
#[derive(Clone, Debug, Serialize, Deserialize)] #[serde(default)]
pub struct Settings { pub at_once: usize, /** None picks the best there is. */ pub engine: Option<Engine>, /** Only work between these hours. */ pub hours: Option<(u8, u8)>, /** Seconds a file must sit still before it counts as finished copying. */ pub settle: u64 }
impl Default for Settings { fn default() -> Self { Settings { at_once: 1, engine: None, hours: None, settle: 30 } } }
#[derive(Clone, Default, Serialize, Deserialize)] #[serde(default)]
struct Config { lines: Vec<Line>, presets: Vec<Preset>, settings: Settings, paused: bool }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum State { Waiting, Running, Done, Failed, Stopped }
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Job { pub id: u64, pub source: PathBuf, pub target: PathBuf, pub line: Option<String>, pub preset: Preset, pub after: After, pub state: State, pub words: Vec<String>, pub warnings: Vec<String>, pub done: f64, pub speed: f64, /** Seconds to go. */ pub left: Option<u64>, pub size_in: u64, pub size_out: u64, pub seconds: f64, pub added: i64, pub started: Option<i64>, pub ended: Option<i64>, pub error: Option<String>, pub engine: Option<Engine> }
#[derive(Default)]
struct Inner { cfg: Config, jobs: Vec<Job>, /** Files already dealt with, by folder and path: their size and time. */ seen: HashMap<String, (u64, i64)>, next: u64, holds: HashMap<u64, Hold>, still: HashMap<String, (u64, i64, Instant)>, tries: HashMap<u64, Try>, line_notes: HashMap<String, String> }
#[derive(Clone, Debug, Serialize)]
pub struct Try { pub id: u64, pub ready: bool, pub error: Option<String>, pub done: f64, /** What the whole file should come to. */ pub guess: u64, pub size_in: u64, pub words: Vec<String>, pub warnings: Vec<String>, #[serde(skip)] pub file: PathBuf }
pub struct Mill { inner: Mutex<Inner>, pub home: PathBuf, pub roots: Vec<PathBuf>, pub engines: Mutex<Vec<Engine>>, pub rev: AtomicU64, poke: AtomicBool, dirty: AtomicBool }

pub fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64) }
const FILMS: [&str; 22] = ["mkv", "mp4", "m4v", "avi", "mov", "wmv", "ts", "m2ts", "mts", "mpg", "mpeg", "webm", "flv", "vob", "ogm", "ogv", "divx", "3gp", "asf", "rmvb", "mxf", "f4v"];
fn is_film(p: &Path) -> bool { let n = p.file_name().unwrap_or_default().to_string_lossy().to_lowercase(); !n.starts_with('.') && p.extension().is_some_and(|e| FILMS.iter().any(|f| e.eq_ignore_ascii_case(f))) }
fn size_time(p: &Path) -> Option<(u64, i64)> { let m = fs::metadata(p).ok()?; m.is_file().then(|| (m.len(), m.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_millis() as i64))) }
/// Every film under a folder, by name. Skips hidden folders, and samples that come with downloads.
pub fn films(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut out = vec![]; let mut todo = vec![(dir.to_path_buf(), 0)]; let mut first = true;
    while let Some((d, deep)) = todo.pop() { let r = match fs::read_dir(&d) { Ok(r) => r, Err(e) if first => return Err(match e.kind() { std::io::ErrorKind::NotFound => "That folder isn't there.".into(), std::io::ErrorKind::PermissionDenied => "RuneMill isn't allowed to read that folder. Check PUID and PGID.".into(), _ => format!("That folder can't be read: {e}") }), Err(_) => continue }; first = false;
        for e in r.flatten() { let n = e.file_name().to_string_lossy().to_lowercase(); if n.starts_with('.') || n == "@eadir" || n == "lost+found" { continue; } let Ok(t) = e.file_type() else { continue }; let p = e.path(); if t.is_dir() { if deep < 24 && n != "sample" { todo.push((p, deep + 1)); } } else if is_film(&p) && !(n.split(|c: char| !c.is_alphanumeric()).any(|w| w == "sample") && size_time(&p).is_some_and(|s| s.0 < 150_000_000)) { out.push(p); } if out.len() > 50_000 { return Ok(out); } } }
    out.sort_by(|a, b| order(&a.to_string_lossy(), &b.to_string_lossy())); Ok(out)
}
/// Episode 2 before episode 10.
pub fn order(a: &str, b: &str) -> std::cmp::Ordering {
    let cut = |s: &str| { let mut v: Vec<(u128, String)> = vec![]; let mut n = String::new(); let mut t = String::new(); for c in s.to_lowercase().chars() { if c.is_ascii_digit() { if !t.is_empty() { v.push((0, std::mem::take(&mut t))); } n.push(c); } else { if !n.is_empty() { v.push((1 + n.chars().take(30).collect::<String>().parse::<u128>().unwrap_or(0), String::new())); n.clear(); } t.push(c); } } if !t.is_empty() { v.push((0, t)); } if !n.is_empty() { v.push((1 + n.chars().take(30).collect::<String>().parse().unwrap_or(0), String::new())); } v };
    cut(a).cmp(&cut(b))
}
#[cfg(unix)] pub fn room(p: &Path) -> Option<(u64, u64)> { use std::os::unix::ffi::OsStrExt; let mut p = p.to_path_buf(); while !p.exists() { if !p.pop() { return None; } } let c = std::ffi::CString::new(p.as_os_str().as_bytes()).ok()?; unsafe { let mut s: libc::statvfs = std::mem::zeroed(); (libc::statvfs(c.as_ptr(), &mut s) == 0).then(|| (s.f_bavail as u64 * s.f_frsize as u64, s.f_blocks as u64 * s.f_frsize as u64)) } }
#[cfg(not(unix))] pub fn room(_: &Path) -> Option<(u64, u64)> { None }
#[cfg(unix)] pub fn hour() -> u8 { unsafe { let t = libc::time(std::ptr::null_mut()); let mut l: libc::tm = std::mem::zeroed(); libc::localtime_r(&t, &mut l); l.tm_hour as u8 } }
#[cfg(not(unix))] pub fn hour() -> u8 { 12 }
fn mb(n: u64) -> String { if n >= 1 << 30 { format!("{:.1} GB", n as f64 / (1u64 << 30) as f64) } else { format!("{} MB", n >> 20) } }
fn put(p: &Path, b: &[u8]) { let t = p.with_extension("part"); if fs::write(&t, b).and_then(|_| fs::rename(&t, p)).is_err() { eprintln!("RuneMill can't save to {}. Check PUID and PGID.", p.display()); } }

impl Mill {
    pub fn open(home: PathBuf, roots: Vec<PathBuf>) -> Arc<Mill> {
        fs::create_dir_all(&home).ok(); let _ = fs::remove_dir_all(home.join("tries")); let mut i = Inner::default();
        fn read<T: for<'a> Deserialize<'a>>(p: PathBuf) -> Option<T> { let b = fs::read(&p).ok()?; match serde_json::from_slice(&b) { Ok(v) => Some(v), Err(e) => { eprintln!("{} is damaged ({e}). It has been set aside as .broken.", p.display()); fs::rename(&p, p.with_extension("broken")).ok(); None } } }
        i.cfg = read(home.join("settings.json")).unwrap_or_default(); i.jobs = read(home.join("jobs.json")).unwrap_or_default(); i.seen = read(home.join("seen.json")).unwrap_or_default(); i.next = i.jobs.iter().map(|j| j.id).max().unwrap_or(0) + 1;
        // Work cut off by a restart starts over.
        for j in i.jobs.iter_mut().filter(|j| j.state == State::Running) { fs::remove_file(part(j)).ok(); j.state = State::Waiting; j.done = 0.; j.left = None; }
        Arc::new(Mill { inner: Mutex::new(i), home, roots, engines: Mutex::new(vec![Engine::Cpu]), rev: AtomicU64::new(1), poke: AtomicBool::new(true), dirty: AtomicBool::new(false) })
    }
    pub fn start(self: &Arc<Self>) {
        let m = self.clone(); thread::spawn(move || { let e = run::engines(); *m.engines.lock().unwrap() = e; m.touch(); });
        let m = self.clone(); thread::spawn(move || loop { m.scan(); for _ in 0..20 { if m.poke.swap(false, Relaxed) { break; } thread::sleep(Duration::from_millis(500)); } });
        let m = self.clone(); thread::spawn(move || loop { m.hand_out(); if m.dirty.swap(false, Relaxed) { m.save_jobs(); } thread::sleep(Duration::from_millis(300)); });
    }
    fn touch(&self) { self.rev.fetch_add(1, Relaxed); }
    fn save(&self, i: &Inner) { put(&self.home.join("settings.json"), &serde_json::to_vec_pretty(&i.cfg).unwrap()); self.touch(); }
    pub fn save_jobs(&self) { let (a, b) = { let i = self.inner.lock().unwrap(); (serde_json::to_vec(&i.jobs).unwrap(), serde_json::to_vec(&i.seen).unwrap()) }; put(&self.home.join("jobs.json"), &a); put(&self.home.join("seen.json"), &b); }
    fn changed(&self) { self.dirty.store(true, Relaxed); self.touch(); }

    /// A path a person may use: real, and inside the folders this mill was given.
    pub fn allowed(&self, p: &Path) -> Result<PathBuf, String> {
        if !p.is_absolute() || p.components().any(|c| matches!(c, std::path::Component::ParentDir)) { return Err("Give the whole path, starting with /.".into()); }
        // The end of it may not exist yet, so check the part that does.
        let mut real = p.to_path_buf(); let mut rest = vec![]; while !real.exists() { rest.push(real.file_name().unwrap_or_default().to_os_string()); if !real.pop() { break; } }
        let mut real = fs::canonicalize(&real).map_err(|_| "That folder isn't there.".to_string())?; for r in rest.into_iter().rev() { real.push(r); }
        if self.roots.iter().any(|r| real.starts_with(fs::canonicalize(r).unwrap_or(r.clone()))) { Ok(real) } else { Err("RuneMill can't reach that folder. Add it to the container first.".into()) }
    }
    fn preset(i: &Inner, id: &str) -> Option<Preset> { built_in().into_iter().chain(i.cfg.presets.iter().cloned()).find(|p| p.id == id) }
    pub fn get_preset(&self, id: &str) -> Option<Preset> { Self::preset(&self.inner.lock().unwrap(), id) }

    // Watching
    fn scan(&self) {
        let (lines, settle) = { let i = self.inner.lock().unwrap(); (i.cfg.lines.iter().filter(|l| l.on).cloned().collect::<Vec<_>>(), i.cfg.settings.settle) }; let mut there = HashSet::new();
        for l in lines {
            let found = match films(&l.input) { Ok(f) => { if self.inner.lock().unwrap().line_notes.remove(&l.id).is_some() { self.touch(); } f } Err(e) => { if self.inner.lock().unwrap().line_notes.insert(l.id.clone(), e.clone()) != Some(e) { self.touch(); } for k in self.inner.lock().unwrap().still.keys().filter(|k| k.starts_with(&l.id)) { there.insert(k.clone()); } continue } };
            for f in found {
                let k = format!("{}|{}", l.id, f.display()); let Some(s) = size_time(&f) else { continue }; there.insert(k.clone()); let mut i = self.inner.lock().unwrap();
                if s.0 == 0 || i.seen.get(&k) == Some(&s) || i.jobs.iter().any(|j| j.source == f && matches!(j.state, State::Waiting | State::Running)) { continue; }
                let e = i.still.entry(k.clone()).or_insert((s.0, s.1, Instant::now())); if (e.0, e.1) != s { *e = (s.0, s.1, Instant::now()); continue; } if e.2.elapsed() < Duration::from_secs(settle) { continue; }
                let Some(p) = Self::preset(&i, &l.preset) else { continue }; i.still.remove(&k); i.seen.insert(k, s); self.add_one(&mut i, &f, &l.input, &l.output, p, Some(l.id.clone()), l.after); self.changed();
            }
        }
        self.inner.lock().unwrap().still.retain(|k, _| there.contains(k));
    }
    /// How many files are still arriving, by folder.
    fn arriving(i: &Inner, l: &str) -> usize { let p = format!("{l}|"); i.still.keys().filter(|k| k.starts_with(&p)).count() }
    fn add_one(&self, i: &mut Inner, f: &Path, base: &Path, out: &Path, p: Preset, line: Option<String>, after: After) {
        let rel = f.strip_prefix(base).unwrap_or(Path::new(f.file_name().unwrap_or_default())); let ext = if p.container == Box_::Mp4 { "mp4" } else { "mkv" };
        let clean = |s: &str| if p.usb { plain_name(s) } else { s.to_string() }; let mut t = out.to_path_buf(); if let Some(d) = rel.parent() { for c in d.components() { t.push(clean(&c.as_os_str().to_string_lossy())); } }
        let stem = clean(&f.file_stem().unwrap_or_default().to_string_lossy()); let from = f.extension().unwrap_or_default().to_string_lossy().to_lowercase();
        // Never write over a file RuneMill didn't make from this very source.
        let taken = |t: &Path| t == f || i.jobs.iter().any(|j| j.target == t && j.source != f && matches!(j.state, State::Waiting | State::Running | State::Done)) || t.exists() && !i.jobs.iter().any(|j| j.target == t && j.source == f && j.state == State::Done);
        let mut full = t.join(format!("{stem}.{ext}")); let mut n = 1; while taken(&full) { full = t.join(if n == 1 { format!("{stem} ({from}).{ext}") } else { format!("{stem} ({from} {n}).{ext}") }); n += 1; if n > 200 { break; } }
        let id = i.next; i.next += 1; i.jobs.push(Job { id, size_in: size_time(f).map_or(0, |s| s.0), source: f.into(), target: full, line, preset: p, after, state: State::Waiting, words: vec![], warnings: vec![], done: 0., speed: 0., left: None, size_out: 0, seconds: 0., added: now(), started: None, ended: None, error: None, engine: None });
        // Remember plenty, but not for ever.
        let over = i.jobs.iter().filter(|j| !matches!(j.state, State::Waiting | State::Running)).count().saturating_sub(2000); if over > 0 { let mut k = over; i.jobs.retain(|j| { let old = !matches!(j.state, State::Waiting | State::Running) && k > 0; if old { k -= 1; } !old }); }
    }
    /// Files or folders someone picked by hand.
    pub fn add(&self, paths: &[PathBuf], out: &Path, preset: &str) -> Result<usize, String> {
        let out = self.allowed(out)?; let mut n = 0; for p in paths { let p = self.allowed(p)?; let (base, list) = if p.is_dir() { if out.starts_with(&p) { return Err("The output folder can't be inside the folder being converted.".into()); } (p.parent().unwrap_or(&p).to_path_buf(), films(&p)?) } else { (p.parent().unwrap_or(&p).to_path_buf(), vec![p.clone()]) };
            let mut i = self.inner.lock().unwrap(); let pr = Self::preset(&i, preset).ok_or("Pick a preset.")?; for f in list { if i.jobs.iter().any(|j| j.source == f && j.preset.id == pr.id && matches!(j.state, State::Waiting | State::Running)) { continue; } self.add_one(&mut i, &f, &base, &out, pr.clone(), None, After::Keep); n += 1; } }
        self.changed(); if n == 0 { Err("There are no new videos there.".into()) } else { Ok(n) }
    }

    // Working
    fn open_now(s: &Settings) -> bool { s.hours.is_none_or(|(a, b)| { let h = hour(); if a == b { true } else if a < b { h >= a && h < b } else { h >= a || h < b } }) }
    fn hand_out(self: &Arc<Self>) {
        let mut i = self.inner.lock().unwrap(); if i.cfg.paused || !Self::open_now(&i.cfg.settings) || i.jobs.iter().filter(|j| j.state == State::Running).count() >= i.cfg.settings.at_once { return; }
        let Some(j) = i.jobs.iter_mut().find(|j| j.state == State::Waiting) else { return }; j.state = State::Running; j.started = Some(now()); j.ended = None; j.error = None; j.done = 0.; let j = j.clone(); let hold: Hold = Default::default(); i.holds.insert(j.id, hold.clone()); let want = i.cfg.settings.engine; drop(i); self.changed();
        let m = self.clone(); thread::spawn(move || { let r = m.work(&j, want, &hold); let mut i = m.inner.lock().unwrap(); i.holds.remove(&j.id); if let Some(k) = i.jobs.iter_mut().find(|k| k.id == j.id) { k.ended = Some(now()); k.left = None; match r { Ok(n) => { k.state = State::Done; k.done = 1.; k.size_out = n; } Err(e) => { if k.state != State::Stopped && k.state != State::Waiting { k.state = State::Failed; k.error = Some(e); } } } } drop(i); m.changed(); });
    }
    fn on(&self, id: u64, f: impl FnOnce(&mut Job)) { if let Some(j) = self.inner.lock().unwrap().jobs.iter_mut().find(|j| j.id == id) { f(j); } }
    pub fn engine(&self, want: Option<Engine>, v: Video) -> Engine { let have = self.engines.lock().unwrap(); match want { Some(e) if have.contains(&e) => e, Some(_) => Engine::Cpu, None if v == Video::Av1 => Engine::Cpu, None => [Engine::Nvidia, Engine::Intel, Engine::Vaapi].into_iter().find(|e| have.contains(e)).unwrap_or(Engine::Cpu) } }
    fn work(&self, j: &Job, want: Option<Engine>, hold: &Hold) -> Result<u64, String> {
        let m = look(&j.source)?; let mut e = self.engine(want, j.preset.video); let mut p = plan::plan(&m, &j.preset, e)?; if !p.slow { e = Engine::Cpu; }
        self.on(j.id, |k| { k.words = p.words.clone(); k.warnings = p.warnings.clone(); k.seconds = m.seconds; k.engine = p.slow.then_some(e); }); self.touch();
        let dir = j.target.parent().ok_or("That output folder isn't usable.")?; fs::create_dir_all(dir).map_err(|e| format!("Can't make the output folder: {e}. Check PUID and PGID."))?;
        if let Some((free, _)) = room(dir) { let need = if p.slow { 500 << 20 } else { m.size + (200 << 20) }; if free < need { return Err(format!("Not enough room in the output folder. There's {} left.", mb(free))); } }
        let t = part(j); let began = Instant::now(); let beat = |b: run::Beat| { let gone = began.elapsed().as_secs_f64(); self.on(j.id, |k| { k.done = b.done; k.speed = b.speed; k.left = (b.done > 0.01 && gone > 3.).then(|| (gone / b.done * (1. - b.done)) as u64); }); self.touch(); };
        let mut r = run::convert(&j.source, &t, &p, &m, None, hold, beat);
        // A graphics card can refuse a file the processor is happy with.
        if let Err(x) = &r && e != Engine::Cpu && x.starts_with("ffmpeg stopped") && self.running(j.id) { p = plan::plan(&m, &j.preset, Engine::Cpu)?; let mut w = p.warnings.clone(); w.push("The graphics card couldn't convert this one, so the processor did.".into()); self.on(j.id, |k| { k.warnings = w; k.engine = Some(Engine::Cpu); k.done = 0.; }); r = run::convert(&j.source, &t, &p, &m, None, hold, beat); }
        let end = r.and_then(|_| run::check(&t, &m, &p)).and_then(|_| { if !self.running(j.id) { return Err("Stopped.".into()); } let n = fs::metadata(&t).map_or(0, |m| m.len()); fs::rename(&t, &j.target).map_err(|e| format!("Couldn't put the result in place: {e}"))?; Ok(n) }); let n = match end { Ok(n) => n, Err(e) => { fs::remove_file(&t).ok(); return Err(e); } };
        if n > m.size && p.slow { self.on(j.id, |k| k.warnings.push("It came out bigger than the original.".into())); }
        if j.after == After::Delete && j.source != j.target && let Err(e) = fs::remove_file(&j.source) { self.on(j.id, |k| k.warnings.push(format!("The original couldn't be deleted: {e}"))); } Ok(n)
    }
    fn running(&self, id: u64) -> bool { self.inner.lock().unwrap().jobs.iter().any(|j| j.id == id && j.state == State::Running) }

    // What the page asks for
    pub fn job(&self, id: u64, what: &str) -> Result<(), String> {
        let mut i = self.inner.lock().unwrap(); let at = i.jobs.iter().position(|j| j.id == id).ok_or("That one is gone.")?; let st = i.jobs[at].state;
        match what {
            "stop" if st == State::Running => { i.jobs[at].state = State::Stopped; let h = i.holds.get(&id).cloned(); drop(i); if let Some(h) = h { run::stop(&h); } }
            "stop" if st == State::Waiting => { i.jobs[at].state = State::Stopped; i.jobs[at].ended = Some(now()); }
            "again" if !matches!(st, State::Running | State::Waiting) => { if i.holds.contains_key(&id) { return Err("It's still stopping. Try again in a moment.".into()); } let mut j = i.jobs.remove(at); if !j.source.exists() { i.jobs.insert(at, j); return Err("The original isn't there any more.".into()); } if let Some(p) = Self::preset(&i, &j.preset.id) { j.preset = p; j.target.set_extension(if j.preset.container == Box_::Mp4 { "mp4" } else { "mkv" }); } j.state = State::Waiting; j.error = None; j.done = 0.; j.warnings.clear(); j.words.clear(); j.ended = None; i.jobs.push(j); }
            "first" if st == State::Waiting => { let j = i.jobs.remove(at); let k = i.jobs.iter().position(|j| j.state == State::Waiting).unwrap_or(i.jobs.len()); i.jobs.insert(k, j); }
            "forget" if !matches!(st, State::Running | State::Waiting) => { i.jobs.remove(at); }
            _ => return Err("It has moved on since you clicked.".into()),
        } self.changed(); Ok(())
    }
    pub fn clear(&self, what: &str) { let mut i = self.inner.lock().unwrap(); match what { "waiting" => i.jobs.retain(|j| j.state != State::Waiting), "ended" => i.jobs.retain(|j| matches!(j.state, State::Waiting | State::Running)), _ => {} } drop(i); self.changed(); }
    pub fn pause(&self, on: bool) { let mut i = self.inner.lock().unwrap(); i.cfg.paused = on; self.save(&i); }
    pub fn set(&self, mut s: Settings) { s.at_once = s.at_once.clamp(1, 16); s.settle = s.settle.clamp(5, 3600); if let Some((a, b)) = s.hours && (a > 23 || b > 23) { s.hours = None; } let mut i = self.inner.lock().unwrap(); i.cfg.settings = s; self.save(&i); }
    pub fn put_preset(&self, mut p: Preset) -> Result<String, String> { p.check()?; p.built_in = false; let mut i = self.inner.lock().unwrap(); if built_in().iter().any(|b| b.id == p.id) { p.id.clear(); } if built_in().iter().chain(&i.cfg.presets).any(|q| q.id != p.id && q.name.eq_ignore_ascii_case(&p.name)) { return Err(format!("There's already a preset called {}.", p.name)); } if p.id.is_empty() { p.id = fresh(); } match i.cfg.presets.iter_mut().find(|q| q.id == p.id) { Some(q) => *q = p.clone(), None => i.cfg.presets.push(p.clone()) } self.save(&i); Ok(p.id) }
    pub fn drop_preset(&self, id: &str) -> Result<(), String> { let mut i = self.inner.lock().unwrap(); if let Some(l) = i.cfg.lines.iter().find(|l| l.preset == id) { return Err(format!("{} uses this preset. Give that folder another one first.", l.name)); } i.cfg.presets.retain(|p| p.id != id); self.save(&i); Ok(()) }
    pub fn put_line(&self, mut l: Line) -> Result<String, String> {
        l.name = l.name.trim().chars().take(60).collect(); l.input = self.allowed(&l.input)?; l.output = self.allowed(&l.output)?; if !l.input.is_dir() { return Err("The input folder isn't there.".into()); } if l.input.starts_with(&l.output) || l.output.starts_with(&l.input) { return Err("The input and output folders can't be inside one another, or RuneMill would convert its own results.".into()); }
        let mut i = self.inner.lock().unwrap(); if Self::preset(&i, &l.preset).is_none() { return Err("Pick a preset.".into()); }
        for o in i.cfg.lines.iter().filter(|o| o.id != l.id) { if o.input.starts_with(&l.output) || l.output.starts_with(&o.input) { return Err(format!("{} watches that output folder, so everything would go round again.", o.name)); } if l.input.starts_with(&o.output) || o.output.starts_with(&l.input) { return Err(format!("{} puts its results in that input folder, so everything would go round again.", o.name)); } if l.input == o.input && l.preset == o.preset { return Err(format!("{} already does exactly this.", o.name)); } }
        if l.name.is_empty() { l.name = l.input.file_name().map_or("Folder".into(), |n| n.to_string_lossy().into_owned()); } fs::create_dir_all(&l.output).map_err(|e| format!("Can't make the output folder: {e}. Check PUID and PGID."))?;
        if l.id.is_empty() { l.id = fresh(); } match i.cfg.lines.iter_mut().find(|o| o.id == l.id) { Some(o) => { if o.input != l.input { let k = format!("{}|", l.id); i.still.retain(|s, _| !s.starts_with(&k)); } let at = i.cfg.lines.iter().position(|o| o.id == l.id).unwrap(); i.cfg.lines[at] = l.clone(); } None => i.cfg.lines.push(l.clone()) } self.save(&i); self.poke.store(true, Relaxed); Ok(l.id)
    }
    pub fn drop_line(&self, id: &str) { let mut i = self.inner.lock().unwrap(); i.cfg.lines.retain(|l| l.id != id); i.jobs.retain(|j| !(j.line.as_deref() == Some(id) && j.state == State::Waiting)); let k = format!("{id}|"); i.seen.retain(|s, _| !s.starts_with(&k)); i.still.retain(|s, _| !s.starts_with(&k)); self.save(&i); drop(i); self.changed(); }
    /// Does a folder over from the start.
    pub fn redo(&self, id: &str) { let mut i = self.inner.lock().unwrap(); let k = format!("{id}|"); i.seen.retain(|s, _| !s.starts_with(&k)); drop(i); self.poke.store(true, Relaxed); self.changed(); }
    pub fn view(&self) -> serde_json::Value {
        let i = self.inner.lock().unwrap(); let run: Vec<&Job> = i.jobs.iter().filter(|j| j.state == State::Running).collect(); let wait: Vec<&Job> = i.jobs.iter().filter(|j| j.state == State::Waiting).collect(); let mut end: Vec<&Job> = i.jobs.iter().filter(|j| !matches!(j.state, State::Running | State::Waiting)).collect(); end.sort_by_key(|j| std::cmp::Reverse((j.ended, j.id))); let good = end.iter().filter(|j| j.state == State::Done);
        let lines: Vec<_> = i.cfg.lines.iter().map(|l| { let mine = |s: State| i.jobs.iter().filter(|j| j.line.as_ref() == Some(&l.id) && j.state == s).count(); let mut v = serde_json::to_value(l).unwrap(); v["waiting"] = mine(State::Waiting).into(); v["running"] = mine(State::Running).into(); v["done"] = mine(State::Done).into(); v["failed"] = mine(State::Failed).into(); v["arriving"] = if l.on { Self::arriving(&i, &l.id) } else { 0 }.into(); v["problem"] = i.line_notes.get(&l.id).cloned().into(); v["room"] = room(&l.output).map(|r| r.0).into(); v }).collect();
        serde_json::json!({ "version": env!("CARGO_PKG_VERSION"), "rev": self.rev.load(Relaxed), "now": now(), "paused": i.cfg.paused, "resting": !Self::open_now(&i.cfg.settings), "running": run, "waiting": &wait[..wait.len().min(200)], "waiting_count": wait.len(), "ended": &end[..end.len().min(300)], "ended_count": end.len(), "done_count": good.clone().count(), "failed_count": end.iter().filter(|j| j.state == State::Failed).count(), "size_in": good.clone().map(|j| j.size_in).sum::<u64>(), "size_out": good.map(|j| j.size_out).sum::<u64>(), "lines": lines, "presets": built_in().iter().chain(&i.cfg.presets).collect::<Vec<_>>(), "settings": i.cfg.settings, "engines": *self.engines.lock().unwrap(), "roots": self.roots, "languages": LANGUAGES.iter().map(|l| (l.0, l.2)).collect::<Vec<_>>() })
    }
    /// What a preset would do to a file, without doing it.
    pub fn explain(&self, f: &Path, p: &Preset) -> Result<serde_json::Value, String> { let f = self.allowed(f)?; let m = look(&f)?; let e = self.engine(self.inner.lock().unwrap().cfg.settings.engine, p.video); let x = plan::plan(&m, p, e)?; Ok(serde_json::json!({ "words": x.words, "warnings": x.warnings, "slow": x.slow, "seconds": m.seconds, "size": m.size, "engine": e })) }
    pub fn try_it(self: &Arc<Self>, f: &Path, p: Preset) -> Result<u64, String> {
        let f = self.allowed(f)?; let m = look(&f)?; let mut p = p; p.container = Box_::Mp4; let want = self.inner.lock().unwrap().cfg.settings.engine; let x = plan::plan(&m, &p, self.engine(want, p.video))?;
        let dir = self.home.join("tries"); fs::create_dir_all(&dir).map_err(|e| format!("Can't write to the settings folder: {e}"))?; let mut i = self.inner.lock().unwrap(); if i.tries.values().any(|t| !t.ready && t.error.is_none()) { return Err("One is already being made.".into()); } for t in i.tries.values() { fs::remove_file(&t.file).ok(); } i.tries.clear();
        let id = i.next; i.next += 1; let file = dir.join(format!("{id}.mp4")); i.tries.insert(id, Try { id, ready: false, error: None, done: 0., guess: 0, size_in: m.size, words: x.words.clone(), warnings: x.warnings.clone(), file: file.clone() }); drop(i);
        let me = self.clone(); thread::spawn(move || { let n = m.seconds.clamp(1., 20.); let at = ((m.seconds - n) / 3.).max(0.); let hold: Hold = Default::default(); let set = |g: &dyn Fn(&mut Try)| if let Some(t) = me.inner.lock().unwrap().tries.get_mut(&id) { g(t) };
            let r = run::convert(&f, &file, &x, &m, Some((at, n)), &hold, |b| set(&|t| t.done = b.done)); let r = match r { Err(e) if e.starts_with("ffmpeg stopped") => plan::plan(&m, &p, Engine::Cpu).and_then(|x| run::convert(&f, &file, &x, &m, Some((at, n)), &hold, |b| set(&|t| t.done = b.done))), r => r };
            let size = fs::metadata(&file).map_or(0, |m| m.len()); set(&|t| match &r { Ok(()) => { t.ready = true; t.guess = if x.slow { (size as f64 / n * m.seconds) as u64 } else { (size as f64 / n * m.seconds).min(m.size as f64) as u64 }; } Err(e) => t.error = Some(e.clone()) }); });
        Ok(id)
    }
    pub fn tried(&self, id: u64) -> Option<Try> { self.inner.lock().unwrap().tries.get(&id).cloned() }
    /// Folders and films in a folder, for picking.
    pub fn browse(&self, p: Option<&Path>) -> Result<serde_json::Value, String> {
        let Some(p) = p else { return Ok(serde_json::json!({ "path": null, "up": null, "folders": self.roots.iter().map(|r| serde_json::json!({ "name": r, "path": r })).collect::<Vec<_>>(), "files": [] })) }; let p = self.allowed(p)?; let (mut d, mut f) = (vec![], vec![]);
        for e in fs::read_dir(&p).map_err(|_| "RuneMill isn't allowed to read that folder. Check PUID and PGID.")?.flatten() { let n = e.file_name().to_string_lossy().into_owned(); if n.starts_with('.') || n == "@eaDir" { continue; } let q = e.path(); let Ok(m) = fs::metadata(&q) else { continue }; if m.is_dir() { d.push((n, q)); } else if is_film(&q) { f.push((n, q, m.len())); } }
        d.sort_by(|a, b| order(&a.0, &b.0)); f.sort_by(|a, b| order(&a.0, &b.0)); let top = self.roots.iter().any(|r| fs::canonicalize(r).is_ok_and(|r| r == p)); Ok(serde_json::json!({ "path": p, "up": if top { None } else { p.parent() }, "top": top, "folders": d.iter().map(|x| serde_json::json!({ "name": x.0, "path": x.1 })).collect::<Vec<_>>(), "files": f.iter().map(|x| serde_json::json!({ "name": x.0, "path": x.1, "size": x.2 })).collect::<Vec<_>>() }))
    }
    /// Lets go of everything cleanly: what was running starts again next time.
    pub fn close(&self) { let h: Vec<(u64, Hold)> = { let mut i = self.inner.lock().unwrap(); for j in i.jobs.iter_mut().filter(|j| j.state == State::Running) { j.state = State::Waiting; j.done = 0.; j.left = None; } i.holds.drain().collect() }; self.save_jobs(); for (_, h) in h { run::stop(&h); } let i = self.inner.lock().unwrap(); for j in &i.jobs { if j.state == State::Waiting { fs::remove_file(part(j)).ok(); } } }
}
/// Hidden, and in the output folder, so putting it in place is instant and nothing picks it up early.
fn part(j: &Job) -> PathBuf { j.target.with_file_name(format!(".runemill-{}.part", j.id)) }
pub fn fresh() -> String { let mut b = [0u8; 6]; getrandom::fill(&mut b).ok(); b.iter().map(|x| format!("{x:02x}")).collect() }

#[cfg(test)]
mod tests { use super::*;
    #[test] fn episodes_sort_like_people_do() { let mut v = ["Show S01E10", "Show S01E2", "show S01E1"]; v.sort_by(|a, b| order(a, b)); assert_eq!(v, ["show S01E1", "Show S01E2", "Show S01E10"]); }
    #[test] fn hours_can_cross_midnight() { let h = hour(); let s = |a, b| Settings { hours: Some((a, b)), ..Default::default() }; assert!(Mill::open_now(&s(h, (h + 1) % 24))); assert!(!Mill::open_now(&s((h + 1) % 24, h))); }
}
