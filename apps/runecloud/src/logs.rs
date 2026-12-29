//! Two logs. The audit log says what was done, by whom, and how it ended. The diagnostic log says how it went underneath.
//! Neither holds a sign-in, a key, a secret's value, what's in a file, or what was said to a model.
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{collections::VecDeque, fs::OpenOptions, io::{Read, Seek, SeekFrom, Write}, path::{Path, PathBuf}, sync::Mutex, time::Instant};

/// How long the diagnostic log is kept, and how big one file gets.
pub const DAYS: i64 = 30; const BIG: u64 = 10 << 20;
/// Where the audit log has got to, kept apart from it, so that cutting off its end shows too.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Head { pub n: u64, pub mark: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Entry { pub n: u64, pub at: String, /** The Azure sign-in. */ pub who: String, /** The Windows account and PC. */ pub on: String, pub act: String, pub what: String, pub end: String, /** The mark of the line before. */ pub prev: String, #[serde(default)] pub mark: String }
type Seal = Box<dyn Fn(&Head) -> Result<(), String> + Send>;
struct Sink { dir: PathBuf, who: String, head: Head, seal: Seal, said: bool }
static SINK: Mutex<Option<Sink>> = Mutex::new(None);
fn sink() -> std::sync::MutexGuard<'static, Option<Sink>> { SINK.lock().unwrap_or_else(|e| e.into_inner()) }
// In tests, only the thread that began the logs writes to them, so tests don't get in each other's way.
#[cfg(test)] thread_local! { static MINE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) }; }
fn mine() -> bool { #[cfg(test)] { MINE.with(|m| m.get()) } #[cfg(not(test))] { true } }
fn now() -> jiff::ZonedDateTime { jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system()) }
fn stamp(z: &jiff::ZonedDateTime) -> String { z.strftime("%Y-%m-%dT%H:%M:%S%.3f%:z").to_string() }
fn flat(s: &str, most: usize) -> String { let t: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(most).collect(); t.split_whitespace().collect::<Vec<_>>().join(" ") }

/// Begins both. Until this is called, nothing is written anywhere.
pub fn start(dir: PathBuf, head: Head, seal: Seal) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| format!("The logs can't be kept: {e}"))?; clear(&dir); *sink() = Some(Sink { dir, who: String::new(), head, seal, said: false });
    let before = std::panic::take_hook(); std::panic::set_hook(Box::new(move |p| { say(Level::Bad, "crash", &format!("{p}")); before(p); })); Ok(())
}
pub fn dir() -> Option<PathBuf> { sink().as_ref().map(|s| s.dir.clone()) }
/// Who's signed in from here on.
pub fn who(w: &str) { if let Some(s) = sink().as_mut() { s.who = flat(w, 200); } }
fn clear(dir: &Path) { let last = now().date().saturating_sub(jiff::Span::new().days(DAYS)); for f in std::fs::read_dir(dir).into_iter().flatten().flatten() { let n = f.file_name().to_string_lossy().into_owned(); if let Some(d) = n.strip_prefix("diagnostic-").filter(|d| d.ends_with(".log")).and_then(|d| d.get(..10)).and_then(|d| d.parse::<jiff::civil::Date>().ok()) && d < last { std::fs::remove_file(f.path()).ok(); } } }

// Diagnostic.
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Level { Info, Warn, Bad }
impl Level { fn word(self) -> &'static str { match self { Level::Info => "INFO ", Level::Warn => "WARN ", Level::Bad => "ERROR" } } }
pub fn say(l: Level, area: &str, text: &str) {
    if !mine() { return; }
    let mut g = match SINK.try_lock() { Ok(g) => g, Err(std::sync::TryLockError::Poisoned(e)) => e.into_inner(), Err(_) if area == "crash" => return, Err(_) => sink() }; let Some(s) = g.as_mut() else { return }; let z = now(); let day = z.strftime("%Y-%m-%d").to_string();
    let mut n = 1; let at = loop { let p = s.dir.join(if n == 1 { format!("diagnostic-{day}.log") } else { format!("diagnostic-{day}-{n}.log") }); if std::fs::metadata(&p).map_or(0, |m| m.len()) < BIG || n == 20 { break p; } n += 1; }; if n == 20 { return; }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(at) { f.write_all(format!("{} {} {area}: {}\r\n", stamp(&z), l.word(), flat(text, 2000)).as_bytes()).ok(); }
}
/// The part of an address that's fit to write down. What comes after the ? can hold keys.
pub fn address(u: &str) -> &str { u.split(['?', '#']).next().unwrap_or("") }
/// Every web call goes through here, whoever makes it.
pub fn web(q: ureq::http::Request<ureq::SendBody<'_>>, next: ureq::middleware::MiddlewareNext<'_>) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> {
    if sink().is_none() { return next.handle(q); } let (m, u) = (q.method().to_string(), address(&q.uri().to_string()).to_string()); let t = Instant::now(); let r = next.handle(q); let ms = t.elapsed().as_millis();
    match &r { Ok(a) => { let id = ["x-ms-correlation-request-id", "x-ms-request-id", "x-github-request-id", "activityid", "request-id"].iter().find_map(|k| a.headers().get(*k)?.to_str().ok()).unwrap_or("none"); let c = a.status().as_u16(); say(if c < 400 { Level::Info } else { Level::Warn }, "web", &format!("{m} {u} answered {c} in {ms} ms, request {id}")); } Err(e) => say(Level::Bad, "web", &format!("{m} {u} failed after {ms} ms: {e}")) } r
}
/// The newest lines, last first.
pub fn recent(most: usize, bad: bool) -> Vec<String> {
    let Some(d) = dir() else { return vec![] }; let mut f: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("diagnostic-"))).collect(); f.sort_by_key(|p| { let n = p.file_stem().unwrap_or_default().to_string_lossy().into_owned(); let k = n.get(22..).and_then(|k| k.parse::<u32>().ok()).unwrap_or(1); (n.get(..21).unwrap_or("").to_string(), k) }); let mut o = vec![];
    for p in f.iter().rev().take(4) { let Ok(mut h) = std::fs::File::open(p) else { continue }; let len = h.metadata().map_or(0, |m| m.len()); let from = len.saturating_sub(2 << 20); h.seek(SeekFrom::Start(from)).ok(); let mut b = vec![]; h.read_to_end(&mut b).ok(); let t = String::from_utf8_lossy(&b); let mut l: VecDeque<&str> = t.lines().collect(); if from > 0 { l.pop_front(); } for x in l.into_iter().rev() { if !bad || x.get(30..35).is_some_and(|w| w == "WARN " || w == "ERROR") { o.push(x.to_string()); if o.len() == most { return o; } } } } o
}

// Audit.
fn mark(e: &Entry) -> String { let mut c = e.clone(); c.mark.clear(); Sha256::digest(serde_json::to_vec(&c).unwrap_or_default()).iter().map(|b| format!("{b:02x}")).collect() }
/// Writes down something that was done. An error means it couldn't be, and anything that changes something should stop.
pub fn audit(act: &str, what: &str, end: &str) -> Result<(), String> {
    if !mine() { return Ok(()); }
    let mut g = sink(); let Some(s) = g.as_mut() else { return Ok(()) }; let z = now(); let mut e = Entry { n: s.head.n + 1, at: stamp(&z), who: s.who.clone(), on: format!("{} on {}", std::env::var("USERNAME").or_else(|_| std::env::var("USER")).unwrap_or_default(), std::env::var("COMPUTERNAME").unwrap_or_default()), act: flat(act, 200), what: flat(what, 1000), end: flat(end, 600), prev: s.head.mark.clone(), mark: String::new() }; e.mark = mark(&e);
    let done = (|| -> std::io::Result<()> { let mut f = OpenOptions::new().create(true).append(true).open(s.dir.join(format!("audit-{}.jsonl", z.year())))?; f.write_all(format!("{}\r\n", serde_json::to_string(&e)?).as_bytes())?; f.sync_data() })().map_err(|x| format!("The audit log couldn't be written: {x}"));
    let done = done.and_then(|()| { s.head = Head { n: e.n, mark: e.mark }; (s.seal)(&s.head) }); if let Err(m) = &done && !s.said { s.said = true; drop(g); say(Level::Bad, "audit", m); } done
}
/// For something that changes Azure. It has to be written down, so having no log at all is an error as well.
pub fn must(act: &str, what: &str, end: &str) -> Result<(), String> { #[cfg(not(test))] if sink().is_none() { return Err("The audit log isn't being kept.".into()); } audit(act, what, end) }
/// The same, for something that only looked, where carrying on is fine.
pub fn noted(act: &str, what: &str, end: &str) { audit(act, what, end).ok(); }
/// Every line of the audit log, oldest first, and what's wrong with it if it's been touched.
pub fn read(dir: &Path, head: &Head) -> (Vec<Entry>, Result<(), String>) {
    let mut f: Vec<PathBuf> = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path()).filter(|p| p.file_name().is_some_and(|n| { let n = n.to_string_lossy(); n.starts_with("audit-") && n.ends_with(".jsonl") })).collect(); f.sort(); let (mut o, mut bad): (Vec<Entry>, Option<String>) = (vec![], None); let (mut prev, mut n) = (String::new(), 0);
    for p in f { let t = match std::fs::read(&p) { Ok(t) => String::from_utf8_lossy(&t).into_owned(), Err(e) => { bad.get_or_insert(format!("{} couldn't be read: {e}", p.display())); continue } }; for l in t.lines().filter(|l| !l.trim().is_empty()) { let Ok(e) = serde_json::from_str::<Entry>(l) else { bad.get_or_insert(format!("A line after number {n} makes no sense.")); continue }; if e.n != n + 1 { bad.get_or_insert(format!("Something is missing or out of place after line {n}.")); } else if e.prev != prev || e.mark != mark(&e) { bad.get_or_insert(format!("Line {} isn't as RuneCloud wrote it.", e.n)); } n = e.n; prev = e.mark.clone(); o.push(e); } }
    if bad.is_none() && (n != head.n || prev != head.mark) { bad = Some(if n < head.n { format!("It ends at line {n}, and RuneCloud wrote {}.", head.n) } else { "It doesn't match what RuneCloud last wrote.".into() }); } (o, bad.map_or(Ok(()), Err))
}
pub fn all() -> (Vec<Entry>, Result<(), String>) { let g = sink(); match g.as_ref() { Some(s) => read(&s.dir, &s.head), None => (vec![], Err("The logs aren't being kept.".into())) } }
/// The audit log as a table, for a spreadsheet.
pub fn table(e: &[Entry]) -> String { let mut o = String::from("Number\tWhen\tWho\tWindows account\tWhat was done\tTo what\tHow it ended\n"); for x in e { let c = |s: &str| { let s = s.replace('\t', " "); if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s } }; o += &format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", x.n, x.at, c(&x.who), c(&x.on), c(&x.act), c(&x.what), c(&x.end)); } o }

#[cfg(test)] mod tests {
    use super::*; use std::sync::Arc;
    /// One test, because there's one log.
    #[test] fn both_logs() {
        MINE.with(|m| m.set(true));
        let d = std::env::temp_dir().join(format!("runecloud-logs-{}", std::process::id())); std::fs::remove_dir_all(&d).ok(); std::fs::create_dir_all(&d).unwrap(); std::fs::write(d.join("diagnostic-2020-01-01.log"), "old").unwrap(); std::fs::write(d.join("audit-2020.jsonl"), "").unwrap();
        let kept: Arc<Mutex<Head>> = Arc::default(); let k = kept.clone(); start(d.clone(), Head::default(), Box::new(move |h| { *k.lock().unwrap() = h.clone(); Ok(()) })).unwrap(); assert!(!d.join("diagnostic-2020-01-01.log").exists() && d.join("audit-2020.jsonl").exists(), "only the diagnostic log clears itself");
        who("alex@contoso.example"); for i in 0..4 { audit("Did a thing", &format!("thing {i}\nwith a break"), "It worked").unwrap(); } let h = kept.lock().unwrap().clone(); let (e, ok) = read(&d, &h); let e: Vec<_> = e; assert_eq!(ok, Ok(())); assert!(e.len() == 4 && e.iter().any(|x| x.what == "thing 3 with a break" && x.who == "alex@contoso.example"));
        let f = std::fs::read_dir(&d).unwrap().flatten().map(|f| f.path()).find(|p| p.to_string_lossy().contains("audit-") && !p.to_string_lossy().contains("2020")).unwrap(); let t = std::fs::read_to_string(&f).unwrap(); let l: Vec<&str> = t.lines().collect(); let put = |v: Vec<String>| { std::fs::write(&f, v.join("\n")).unwrap(); read(&d, &h).1 }; let own = |l: &[&str]| l.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        let mut x = own(&l); x[1] = x[1].replace("thing 1", "thing 9").replace("It worked", "It failed"); assert!(put(x).unwrap_err().contains("isn't as")); let mut x = own(&l); x.remove(2); assert!(put(x).unwrap_err().contains("missing")); let mut x = own(&l); x.pop(); assert!(put(x).unwrap_err().contains("It ends at")); let mut x = own(&l); x.swap(0, 1); assert!(put(x).is_err()); assert_eq!(put(own(&l)), Ok(()));
        // What goes over the wire is written down without the parts that could hold a key.
        let a = crate::pretend::Azure::start(); let z = crate::azure::Az::pretend(&a.base); let mut g = crate::answer::Ledger::default(); g.open(crate::answer::Spot::new("x", "x", "x"), z.arm("/subscriptions?api-version=1&sig=hunter2")); g.open(crate::answer::Spot::new("Secrets", "kv", "kv"), z.vault("https://kv-payroll-dev-001.vault.azure.net/", "secrets")); say(Level::Info, "x", "line\nbreak");
        let r = recent(500, false); let t = r.join("\n"); assert!(t.contains("GET ") && t.contains("/subscriptions answered 200 in") && t.contains("request made-up-403"), "{t}"); assert!(!t.contains("hunter2") && !t.contains("made-up\"") && !t.to_lowercase().contains("bearer")); assert!(r.iter().all(|l| l.get(..4) == Some(&now().year().to_string())), "one thing, one line: {t}"); assert!(recent(500, true).iter().all(|l| !l.contains("INFO")) && !recent(500, true).is_empty());
        // If it can't be written, whoever asked is told, so nothing gets changed off the record.
        sink().as_mut().unwrap().dir = d.join("nowhere"); assert!(audit("a", "b", "c").is_err()); *sink() = None; assert!(audit("a", "b", "c").is_ok()); assert!(table(&e).lines().nth(1).unwrap().split('\t').count() == 7); std::fs::remove_dir_all(&d).ok();
    }
}
