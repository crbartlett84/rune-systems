use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, Sizable as _, TitleBar, WindowExt as _, button::{Button, ButtonVariants as _}, h_flex, input::{Input, InputEvent, InputState}, notification::Notification, scroll::ScrollableElement as _, tooltip::Tooltip, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rune_ui::*;
use runetrail::{find::*, format::{Level, Parts}, log::*, stamp};
use std::{cell::{Cell, RefCell}, collections::HashMap, ops::Range, path::{Path, PathBuf}, rc::Rc, sync::{Arc, RwLock, atomic::{AtomicBool, AtomicU64, Ordering::Relaxed}}, thread, time::{Duration, Instant}};

actions!(runetrail, [OpenFiles, OpenFolder, Find, NextMatch, PrevMatch, Copy, CloseTab, NextTab, ShowTimeline, Up, Down, PageUp, PageDown, Top, Bottom, Deselect]);

const ROW: f32 = 26.;
const SLOTS: usize = 180;
/// One colour a log on the timeline. Red, yellow and green are kept for meaning.
const LANES: [u32; 8] = [VOLT, EMBER, 0x7ee8f2, 0xb08cff, 0xff8fc7, 0x8fb4ff, 0xffc08a, 0x6fd6c0];

struct Open { id: u16, name: String, path: PathBuf, log: Arc<RwLock<Log>>, seen: Arc<AtomicU64>, stop: Arc<AtomicBool>, matches: Option<Arc<Vec<u32>>>, scanned: usize }
#[derive(Clone, Copy, PartialEq, Debug)]
enum Tab { Timeline, One(u16) }
#[derive(Clone)]
enum Rows { All(u16, usize), Some(u16, Arc<Vec<u32>>), Merged(Arc<Vec<At>>) }
impl Rows {
    fn len(&self) -> usize { match self { Rows::All(_, n) => *n, Rows::Some(_, v) => v.len(), Rows::Merged(v) => v.len() } }
    fn at(&self, i: usize) -> Option<At> { match self { Rows::All(l, n) => (i < *n).then_some(At { log: *l, entry: i as u32 }), Rows::Some(l, v) => v.get(i).map(|e| At { log: *l, entry: *e }), Rows::Merged(v) => v.get(i).copied() } }
    fn place(&self, a: At) -> Option<usize> { match self { Rows::All(l, n) => (a.log == *l && (a.entry as usize) < *n).then_some(a.entry as usize), Rows::Some(l, v) => if a.log == *l { v.binary_search(&a.entry).ok() } else { None }, Rows::Merged(v) => v.iter().position(|x| *x == a) } }
}
/// What a background pass hands back.
struct Work { token: u64, matches: Vec<(u16, Arc<Vec<u32>>, usize)>, merged: Option<Arc<Vec<At>>>, shape: Shape, marks: Vec<u64> }
struct Row { time: Option<i64>, fine: bool, own: bool, level: Level, parts: Parts }

pub struct RuneTrail {
    logs: Vec<Open>, next_id: u16, tab: Tab, rows: Rows, merged: Option<Arc<Vec<At>>>, query: Query, only: bool, wrong: Option<String>, pattern: Option<regex::bytes::Regex>,
    token: Arc<AtomicU64>, busy: bool, again: bool, last: Instant, shape: Shape, marks: Vec<u64>,
    top: f64, follow: bool, picked: Option<At>, utc: bool, wanted: Option<At>,
    area: Rc<Cell<Bounds<Pixels>>>, chart: Rc<Cell<Bounds<Pixels>>>, drag: bool, cache: RefCell<HashMap<At, Rc<Row>>>,
    search: Entity<InputState>, focus: FocusHandle, _subs: Vec<Subscription>,
}

fn watch(log: Arc<RwLock<Log>>, seen: Arc<AtomicU64>, stop: Arc<AtomicBool>) {
    thread::Builder::new().name("log".into()).spawn(move || while !stop.load(Relaxed) {
        let more = log.write().unwrap().index_more();
        match more {
            Ok(true) => { seen.fetch_add(1, Relaxed); }
            _ => {
                seen.fetch_add(1, Relaxed);
                loop {
                    thread::sleep(Duration::from_millis(250));
                    if stop.load(Relaxed) { return; }
                    // Asked under a read lock first, so an idle log never blocks the screen.
                    let (path, size) = { let l = log.read().unwrap(); (l.path.clone(), l.size) };
                    if std::fs::metadata(&path).is_ok_and(|m| m.len() == size) { continue; }
                    match log.write().unwrap().check() { Ok(Tail::Same) | Err(_) => continue, Ok(Tail::Restarted) => { seen.fetch_add(1 << 32, Relaxed); break } Ok(Tail::Grew) => break }
                }
            }
        }
    }).ok();
}

fn clock(ms: i64) -> (String, String) {
    let (y, m, d) = stamp::civil(ms.div_euclid(86_400_000));
    let t = ms.rem_euclid(86_400_000);
    (format!("{y}-{m:02}-{d:02}"), format!("{:02}:{:02}:{:02}.{:03}", t / 3_600_000, t / 60_000 % 60, t / 1000 % 60, t % 1000))
}
fn commas(n: usize) -> String { let s = n.to_string(); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { o.push(','); } o.push(c); } o }
fn hue_of(l: Level) -> u32 { match l { Level::Fatal | Level::Error => GONE, Level::Warn => CHANGED, Level::Debug => FAINT, _ => MUTED } }

/// Error codes written in some text, with what Windows says they mean.
fn codes(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    let mut add = |shown: String, code: u32| if code != 0 && out.len() < 4 && !out.iter().any(|o| o.0 == shown) && let Some(t) = rune_win::error::explain(code) { out.push((shown, t)); };
    let b = text.as_bytes();
    for (i, _) in text.match_indices("0x").chain(text.match_indices("0X")) {
        let n = b[i + 2..].iter().take_while(|c| c.is_ascii_hexdigit()).count();
        if n == 8 && let Ok(c) = u32::from_str_radix(&text[i + 2..i + 10], 16) && c >> 28 >= 8 { add(text[i..i + 10].to_string(), c); }
    }
    let low = text.to_ascii_lowercase();
    for (i, w) in low.match_indices("error ").chain(low.match_indices("error: ")).chain(low.match_indices("error code ")).chain(low.match_indices("error=")) {
        let n: String = low[i + w.len()..].chars().take_while(char::is_ascii_digit).collect();
        let next = low[i + w.len() + n.len()..].chars().next();
        if (1..=5).contains(&n.len()) && !next.is_some_and(|c| c.is_alphanumeric() || c == '.' || c == 'x') && let Ok(c) = n.parse() { add(format!("Error {n}"), c); }
    }
    out
}

/// Logs worth looking at that this PC already keeps.
fn on_this_pc() -> Vec<(&'static str, PathBuf)> {
    let win = PathBuf::from(std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
    let data = PathBuf::from(std::env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()));
    [("Windows servicing and updates", win.join(r"Logs\CBS\CBS.log")), ("Image servicing (DISM)", win.join(r"Logs\DISM\dism.log")), ("Driver installs", win.join(r"INF\setupapi.dev.log")), ("Windows setup", win.join(r"Panther\setupact.log")), ("Intune management", data.join(r"Microsoft\IntuneManagementExtension\Logs\IntuneManagementExtension.log")), ("ConfigMgr policy", win.join(r"CCM\Logs\PolicyAgent.log")), ("Group Policy", win.join(r"debug\usermode\gpsvc.log")), ("Windows Defender", data.join(r"Microsoft\Windows Defender\Support\MPLog.log"))]
        .into_iter().filter(|(_, p)| std::fs::metadata(p).is_ok_and(|m| m.len() > 0)).collect()
}
fn logs_in(dir: &Path) -> (Vec<PathBuf>, usize) {
    let mut found = vec![];
    fn walk(d: &Path, deep: usize, out: &mut Vec<(std::time::SystemTime, PathBuf)>) {
        let Ok(r) = std::fs::read_dir(d) else { return };
        for e in r.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() { if deep > 0 { walk(&e.path(), deep - 1, out); } continue; }
            let p = e.path();
            let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase()).unwrap_or_default();
            if matches!(ext.as_str(), "log" | "txt" | "json" | "jsonl" | "ndjson" | "csv" | "tsv" | "out" | "err" | "lo_" | "trace") || ext.is_empty() && p.file_name().is_some_and(|n| ["syslog", "messages", "secure", "kern", "auth"].iter().any(|k| n.to_string_lossy().starts_with(k))) {
                if let Ok(m) = e.metadata() && m.len() > 0 { out.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), p)); }
            }
        }
    }
    walk(dir, 2, &mut found);
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    let extra = found.len().saturating_sub(30);
    (found.into_iter().take(30).map(|f| f.1).collect(), extra)
}

impl RuneTrail {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search every line"));
        let subs = vec![cx.subscribe_in(&search, window, |a: &mut Self, s, e: &InputEvent, w, cx| match e {
            InputEvent::Change => { a.query.text = s.read(cx).value().to_string(); a.asked(cx); }
            InputEvent::PressEnter { shift, .. } => a.step(!shift, w, cx),
            _ => {}
        })];
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(60)).await;
            if this.update(cx, |a, cx| a.tick(cx)).is_err() { break; }
        }).detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { logs: vec![], next_id: 0, tab: Tab::Timeline, rows: Rows::Merged(Default::default()), merged: None, query: Default::default(), only: true, wrong: None, pattern: None, token: Default::default(), busy: false, again: false, last: Instant::now(), shape: Default::default(), marks: vec![], top: 0., follow: false, picked: None, utc: false, wanted: None, area: Default::default(), chart: Default::default(), drag: false, cache: Default::default(), search, focus, _subs: subs }
    }

    pub fn open(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        let mut files = vec![];
        for p in paths {
            if p.is_dir() { let (f, extra) = logs_in(&p); if f.is_empty() { w.push_notification(Notification::info(format!("No logs found in {}.", p.display())), cx); } if extra > 0 { w.push_notification(Notification::info(format!("Opened the 30 newest logs. {extra} older ones were left out.")), cx); } files.extend(f); } else { files.push(p); }
        }
        let first = self.logs.is_empty();
        let mut added = None;
        for p in files {
            if let Some(o) = self.logs.iter().find(|o| o.path == p) { added = Some(o.id); continue; }
            let mut magic = [0u8; 8];
            if let Ok(mut f) = std::fs::File::open(&p) { use std::io::Read; f.read(&mut magic).ok(); }
            if magic.starts_with(b"ElfFile\0") || p.extension().is_some_and(|e| e.eq_ignore_ascii_case("etl")) { w.push_notification(Notification::info(format!("{} is a Windows event file. Those come in the next version.", p.file_name().unwrap_or_default().to_string_lossy())), cx); continue; }
            match Log::open(&p) {
                Ok(l) => {
                    let (id, name) = (self.next_id, l.name.clone());
                    self.next_id += 1;
                    let (log, seen, stop) = (Arc::new(RwLock::new(l)), Arc::new(AtomicU64::new(1)), Arc::new(AtomicBool::new(false)));
                    watch(log.clone(), seen.clone(), stop.clone());
                    self.logs.push(Open { id, name, path: p, log, seen, stop, matches: None, scanned: 0 });
                    added = Some(id);
                }
                Err(e) => w.push_notification(Notification::error(match e.kind() { std::io::ErrorKind::PermissionDenied => format!("Windows won't let you read {}. Run RuneTrail as administrator to open it.", p.display()), std::io::ErrorKind::NotFound => format!("{} isn't there any more.", p.display()), _ => format!("Couldn't open {}: {e}", p.display()) }), cx),
            }
        }
        // Two logs of the same name show the folder they came from.
        let file = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let all: Vec<String> = self.logs.iter().map(|o| file(&o.path)).collect();
        for (o, n) in self.logs.iter_mut().zip(&all) { o.name = if all.iter().filter(|x| *x == n).count() > 1 { format!("{}\\{n}", o.path.parent().map(file).unwrap_or_default()) } else { n.clone() }.into(); }
        if let Some(id) = added { self.tab = if first && self.logs.len() > 1 { Tab::Timeline } else { Tab::One(id) }; self.top = 0.; self.picked = None; self.follow = false; }
        self.refresh(cx);
    }
    fn close(&mut self, id: u16, cx: &mut Context<Self>) {
        let Some(i) = self.logs.iter().position(|o| o.id == id) else { return };
        self.logs.remove(i).stop.store(true, Relaxed);
        self.cache.borrow_mut().retain(|a, _| a.log != id);
        if self.picked.is_some_and(|p| p.log == id) { self.picked = None; }
        if self.tab == Tab::One(id) || self.logs.len() < 2 { self.tab = self.logs.get(i.min(self.logs.len().saturating_sub(1))).map_or(Tab::Timeline, |o| Tab::One(o.id)); self.top = 0.; }
        self.refresh(cx);
    }
    fn ask_files(&mut self, folder: bool, w: &mut Window, cx: &mut Context<Self>) {
        let r = cx.prompt_for_paths(PathPromptOptions { files: !folder, directories: folder, multiple: true, prompt: None });
        cx.spawn_in(w, async move |this, cx| { if let Ok(Ok(Some(p))) = r.await { this.update_in(cx, |a, w, cx| a.open(p, w, cx)).ok(); } }).detach();
    }

    /// The question changed: start over.
    fn asked(&mut self, cx: &mut Context<Self>) {
        match self.query.pattern() { Ok(p) => { self.pattern = p; self.wrong = None; } Err(e) => { self.wrong = Some(e); cx.notify(); return; } }
        for o in &mut self.logs { o.matches = None; o.scanned = 0; }
        self.wanted = self.picked.or_else(|| self.rows.at(self.top as usize)).or(self.wanted);
        self.refresh(cx);
    }
    fn refresh(&mut self, cx: &mut Context<Self>) { self.token.fetch_add(1, Relaxed); self.again = true; self.busy = false; self.show(); cx.notify(); self.tick(cx); }

    fn marks_now(&self) -> Vec<u64> { self.logs.iter().map(|o| (o.id as u64) << 48 ^ o.seen.load(Relaxed)).collect() }
    fn tick(&mut self, cx: &mut Context<Self>) {
        if self.busy { return; }
        let marks = self.marks_now();
        let grew = marks != self.marks;
        if !(self.again || grew && self.last.elapsed() > Duration::from_millis(480)) { return; }
        self.again = false;
        self.busy = true;
        let token = self.token.load(Relaxed);
        let (live, query, pattern, tab) = (self.token.clone(), self.query.clone(), self.pattern.clone(), self.tab);
        let old: HashMap<u64, u64> = self.marks.iter().map(|m| (m >> 48, m & 0xFFFF_FFFF_FFFF)).collect();
        let logs: Vec<_> = self.logs.iter().map(|o| { let restarted = old.get(&(o.id as u64)).is_some_and(|m| m >> 32 != o.seen.load(Relaxed) >> 32); (o.id, o.log.clone(), if restarted { None } else { o.matches.clone() }, if restarted { 0 } else { o.scanned }, restarted) }).collect();
        if logs.iter().any(|l| l.4) { let gone: Vec<u16> = logs.iter().filter(|l| l.4).map(|l| l.0).collect(); self.cache.borrow_mut().retain(|a, _| !gone.contains(&a.log)); }
        cx.spawn(async move |this, cx| {
            let work = cx.background_executor().spawn(async move {
                let mut matches = vec![];
                if !query.is_all() {
                    for (id, log, had, scanned, _) in &logs {
                        if !matches!(tab, Tab::Timeline) && tab != Tab::One(*id) { continue; }
                        let l = log.read().unwrap();
                        // The last entry may have grown, so it is looked at again.
                        let from = scanned.saturating_sub(1).min(l.len());
                        let mut all: Vec<u32> = had.as_deref().cloned().unwrap_or_default();
                        while all.last().is_some_and(|e| *e as usize >= from) { all.pop(); }
                        all.extend(search(&l, &query, pattern.as_ref(), from, |_| live.load(Relaxed) == token));
                        matches.push((*id, Arc::new(all), l.len()));
                    }
                }
                let held: Vec<_> = logs.iter().filter(|(id, ..)| tab == Tab::Timeline || tab == Tab::One(*id)).map(|(id, l, ..)| (*id, l.read().unwrap())).collect();
                let merged = (tab == Tab::Timeline && live.load(Relaxed) == token).then(|| Arc::new(merge(&held.iter().map(|(id, l)| (*id, &**l, matches.iter().find(|m| m.0 == *id).map(|m| &m.1[..]))).collect::<Vec<_>>())));
                let shape = shape(&held.iter().map(|(_, l)| &**l).collect::<Vec<_>>(), SLOTS);
                Work { token, matches, merged, shape, marks }
            }).await;
            this.update(cx, |a, cx| a.took(work, cx)).ok();
        }).detach();
    }
    fn took(&mut self, w: Work, cx: &mut Context<Self>) {
        if w.token != self.token.load(Relaxed) { return; }
        self.busy = false;
        self.last = Instant::now();
        self.marks = w.marks;
        self.shape = w.shape;
        for (id, m, n) in w.matches { if let Some(o) = self.logs.iter_mut().find(|o| o.id == id) { o.matches = Some(m); o.scanned = n; } }
        if w.merged.is_some() { self.merged = w.merged; }
        self.show();
        if let Some(a) = self.wanted.take() && let Some(i) = self.rows.place(a) { self.reveal(i); }
        cx.notify();
    }
    /// Picks which rows the list shows from what is already known.
    fn show(&mut self) {
        self.rows = match self.tab {
            Tab::Timeline => Rows::Merged(self.merged.clone().unwrap_or_default()),
            Tab::One(id) => match self.logs.iter().find(|o| o.id == id) {
                Some(o) => match &o.matches { Some(m) if self.only && !self.query.is_all() => Rows::Some(id, m.clone()), _ => Rows::All(id, o.log.read().unwrap().len()) },
                None => Rows::Merged(Default::default()),
            },
        };
        if self.follow { self.top = f64::MAX; }
        self.top = self.top.clamp(0., self.lowest());
    }
    fn height(&self) -> f64 { (f32::from(self.area.get().size.height) / ROW) as f64 }
    fn lowest(&self) -> f64 { (self.rows.len() as f64 - self.height().floor()).max(0.) }
    fn reveal(&mut self, i: usize) { let (i, h) = (i as f64, self.height().floor()); if i < self.top + 1. || i > self.top + h - 2. { self.top = (i - (h / 2.).floor()).clamp(0., self.lowest()); } }
    fn scroll(&mut self, by: f64, cx: &mut Context<Self>) {
        self.top = (self.top + by).clamp(0., self.lowest());
        // Scrolling up means "let me read"; reaching the end means "keep up".
        self.follow = by > 0. && self.top >= self.lowest() && self.rows.len() > 0 || self.follow && by >= 0.;
        cx.notify();
    }
    fn go(&mut self, i: usize, cx: &mut Context<Self>) { if let Some(a) = self.rows.at(i) { self.picked = Some(a); self.follow = false; self.reveal(i); cx.notify(); } }
    fn move_by(&mut self, by: isize, cx: &mut Context<Self>) {
        let n = self.rows.len();
        if n == 0 { return; }
        let i = match self.picked.and_then(|p| self.rows.place(p)) { Some(i) => i.saturating_add_signed(by).min(n - 1), None => (self.top as usize).min(n - 1) };
        self.go(i, cx);
    }
    /// The next or previous match, wherever the reader is now.
    fn step(&mut self, forward: bool, w: &mut Window, cx: &mut Context<Self>) {
        if self.query.is_all() { return; }
        if matches!(self.rows, Rows::All(..)) && let Tab::One(id) = self.tab {
            let Some(m) = self.logs.iter().find(|o| o.id == id).and_then(|o| o.matches.clone()) else { return };
            let here = self.picked.map_or(self.top as u32, |p| p.entry);
            let i = if forward { m.partition_point(|e| *e <= here) } else { m.partition_point(|e| *e < here).wrapping_sub(1) };
            match m.get(i).or(if forward { m.first() } else { m.last() }) { Some(e) => self.go(*e as usize, cx), None => w.push_notification(Notification::info("Nothing matches."), cx) }
        } else { self.move_by(if forward { 1 } else { -1 }, cx); }
    }
    fn jump_to_time(&mut self, t: i64, cx: &mut Context<Self>) {
        let (mut lo, mut hi) = (0, self.rows.len());
        while lo < hi { let mid = (lo + hi) / 2; let when = self.rows.at(mid).and_then(|a| self.when(a)); if when.is_none_or(|x| x < t) { lo = mid + 1; } else { hi = mid; } }
        self.follow = false;
        self.top = (lo as f64 - 3.).clamp(0., self.lowest());
        cx.notify();
    }
    fn when(&self, a: At) -> Option<i64> { let l = self.logs.iter().find(|o| o.id == a.log)?.log.read().unwrap(); ((a.entry as usize) < l.len()).then(|| l.utc(a.entry as usize)).flatten() }
    fn row(&self, a: At) -> Option<Rc<Row>> {
        if let Some(r) = self.cache.borrow().get(&a) { return Some(r.clone()); }
        let l = self.logs.iter().find(|o| o.id == a.log)?.log.read().unwrap();
        let i = a.entry as usize;
        if i >= l.len() { return None; }
        let r = Rc::new(Row { time: l.utc(i), fine: l.fine, own: l.own_time(i), level: l.level(i), parts: l.format.parts(&l.read(i, 6000), &l.header) });
        // The last entry can still be half written, so it is read afresh each time.
        if i + 1 == l.len() { return Some(r); }
        let mut c = self.cache.borrow_mut();
        if c.len() > 3000 { c.clear(); }
        c.insert(a, r.clone());
        Some(r)
    }
    fn shown_time(&self, utc: i64) -> i64 { if self.utc { utc } else { to_local(utc) } }
    fn lane(&self, id: u16) -> u32 { LANES[self.logs.iter().position(|o| o.id == id).unwrap_or(0) % LANES.len()] }
    fn copy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.picked else { return };
        let Some(o) = self.logs.iter().find(|o| o.id == a.log) else { return };
        let t = o.log.read().unwrap().read(a.entry as usize, 1 << 20);
        cx.write_to_clipboard(ClipboardItem::new_string(t));
        w.push_notification(Notification::success("Copied the entry"), cx);
    }

    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |on: bool, id: SharedString, label: SharedString, c: Option<u32>| h_flex().id(id).role(Role::Tab).aria_label(label.clone()).aria_selected(on).test_support().h(px(34.)).px(px(12.)).gap(px(8.)).flex_shrink_0().rounded(px(10.)).border_1().cursor_pointer().text_size(px(13.))
            .map(|d| if on { d.bg(linear_gradient(180., linear_color_stop(sheen(0.16), 0.), linear_color_stop(sheen(0.05), 1.))).border_color(sheen(0.18)).text_color(hue(TEXT, 1.)) } else { d.border_color(hue(0, 0.)).text_color(hue(MUTED, 1.)).hover(|s| s.bg(sheen(0.06)).text_color(hue(TEXT, 1.))) })
            .when_some(c, |d, c| d.child(div().size(px(8.)).rounded(px(2.)).bg(hue(c, 1.)).when(on, |d| d.shadow(glow(c, 0.7)))))
            .child(div().max_w(px(220.)).truncate().child(label));
        h_flex().w_full().h(px(36.)).gap(px(6.)).child(div().id("tabs").flex().flex_1().min_w_0().gap(px(6.)).overflow_x_scroll()
            .when(self.logs.len() > 1, |d| d.child(tab(self.tab == Tab::Timeline, "tab-timeline".into(), "Timeline".into(), None).child(div().text_color(hue(FAINT, 1.)).child(format!("{} logs", self.logs.len()))).on_click(cx.listener(|a, _, _, cx| a.go_tab(Tab::Timeline, cx)))))
            .children(self.logs.iter().map(|o| { let id = o.id; tab(self.tab == Tab::One(id), format!("tab-{id}").into(), o.name.clone().into(), (self.logs.len() > 1).then(|| self.lane(id))).on_click(cx.listener(move |a, _, _, cx| a.go_tab(Tab::One(id), cx)))
                .child(div().id(("close", id as usize)).role(Role::Button).aria_label(format!("Close {}", o.name)).test_support().ml(px(-2.)).size(px(18.)).flex().items_center().justify_center().rounded(px(5.)).hover(|s| s.bg(sheen(0.14))).child(Icon::new(IconName::X).size(px(12.)).text_color(hue(MUTED, 1.))).on_click(cx.listener(move |a, _, _, cx| { cx.stop_propagation(); a.close(id, cx) }))) })))
    }
    fn go_tab(&mut self, t: Tab, cx: &mut Context<Self>) {
        if self.tab == t { return; }
        // Stay at the same moment when moving between a log and the timeline.
        let here = self.picked.or_else(|| self.rows.at(self.top as usize));
        let when = here.and_then(|a| self.when(a));
        self.tab = t;
        self.follow = false;
        self.wanted = here;
        self.refresh(cx);
        if let (Tab::One(id), Some(t)) = (t, when) && here.is_some_and(|a| a.log != id) { self.wanted = None; self.jump_to_time(t, cx); }
    }

    fn strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (s, keep) = (self.shape.clone(), self.chart.clone());
        let mark = self.picked.or_else(|| self.rows.at(self.top as usize)).and_then(|a| self.when(a)).filter(|_| s.to > s.from).map(|t| ((t - s.from) as f32 / (s.to - s.from) as f32).clamp(0., 1.));
        let ends = (s.to > s.from).then(|| { let f = |t| { let (d, c) = clock(self.shown_time(t)); format!("{d} {}", &c[..5]) }; (f(s.from), f(s.to)) });
        glass().id("strip").w_full().h(px(78.)).flex_shrink_0().px(px(14.)).pt(px(9.)).pb(px(5.)).cursor_pointer().flex().flex_col().gap(px(3.)).tooltip(|w, cx| Tooltip::new("Everything in view, over time. Orange is errors. Click to go there").build(w, cx))
            .child(div().flex_1().min_h_0().child(canvas(move |b, _, _| keep.set(b), move |b, _, w, _| {
                let top = s.all.iter().copied().max().unwrap_or(0).max(1) as f32;
                let (wd, ht) = (f32::from(b.size.width) / SLOTS as f32, f32::from(b.size.height));
                // A square root keeps quiet stretches visible beside a burst.
                let tall = |n: u32| if n == 0 { 0. } else { ((n as f32 / top).sqrt() * ht).max(2.) };
                for (i, n) in s.all.iter().enumerate() {
                    let x = b.origin.x + px(i as f32 * wd);
                    for (n, c, a) in [(*n, VOLT, 0.62), (s.bad[i], EMBER, 1.)] { let h = tall(n); if h > 0. { w.paint_quad(fill(Bounds::new(point(x, b.origin.y + px(ht - h)), size(px((wd - 1.).max(1.)), px(h))), hue(c, a)).corner_radii(px(1.))); } }
                }
                if let Some(m) = mark { let x = b.origin.x + px(m * f32::from(b.size.width) - 1.); w.paint_quad(fill(Bounds::new(point(x - px(3.), b.origin.y - px(3.)), size(px(8.), px(ht + 6.))), hue(TEXT, 0.10))); w.paint_quad(fill(Bounds::new(point(x, b.origin.y - px(3.)), size(px(2.), px(ht + 6.))), hue(TEXT, 0.95))); }
            }).size_full()))
            .child(h_flex().w_full().justify_between().text_size(px(11.)).line_height(px(14.)).font_family(MONO).text_color(hue(FAINT, 1.)).map(|d| match ends { Some((a, b)) => d.child(a).child(b), None => d.child("No times in this log") }))
            .on_click(cx.listener(|a, e: &ClickEvent, _, cx| { let b = a.chart.get(); let f = f32::from(e.position().x - b.origin.x) / f32::from(b.size.width).max(1.); if a.shape.to > a.shape.from { let t = a.shape.from + ((a.shape.to - a.shape.from) as f64 * f.clamp(0., 1.) as f64) as i64; a.jump_to_time(t, cx); } }))
    }

    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let worst = self.query.worst;
        let level = |l: Level| cx.listener(move |a: &mut Self, _: &ClickEvent, _, cx| { a.query.worst = if a.query.worst == Some(l) { None } else { Some(l) }; a.only = true; a.asked(cx); });
        let one = match self.tab { Tab::One(id) => self.logs.iter().find(|o| o.id == id), _ => None };
        let clock = one.and_then(|o| { let l = o.log.read().unwrap(); l.unstated().then_some((l.clock, l.yearless, l.slashed)) });
        let total = match self.tab { Tab::One(_) => one.map_or(0, |o| o.log.read().unwrap().len()), Tab::Timeline => self.logs.iter().map(|o| o.log.read().unwrap().len()).sum() };
        let found = if self.query.is_all() { None } else { match self.tab { Tab::One(_) => one.and_then(|o| o.matches.as_ref()).map(|m| m.len()), Tab::Timeline => Some(self.rows.len()) } };
        h_flex().w_full().h(px(32.)).gap(px(8.)).pl(px(1.))
            .child(chip("only-errors", "Errors", worst == Some(Level::Error), GONE, "Only errors", level(Level::Error)))
            .child(chip("warnings-up", "Warnings and errors", worst == Some(Level::Warn), CHANGED, "Only warnings and errors", level(Level::Warn)))
            .child(div().w(px(1.)).h(px(16.)).bg(sheen(0.14)))
            .child(chip("regex", "Regex", self.query.regex, VOLT, "Treat the search as a regular expression", cx.listener(|a, _, _, cx| { a.query.regex = !a.query.regex; a.asked(cx); })))
            .child(chip("case", "Match case", self.query.case, VOLT, "Tell capitals and small letters apart", cx.listener(|a, _, _, cx| { a.query.case = !a.query.case; a.asked(cx); })))
            .when(!self.query.is_all() && self.tab != Tab::Timeline, |d| d.child(chip("context", "Show lines around", !self.only, VOLT, "Keep every line and step through matches with F3", cx.listener(|a, _, _, cx| { a.wanted = a.picked.or_else(|| a.rows.at(a.top as usize)); a.only = !a.only; a.show(); if let Some(x) = a.wanted.take() && let Some(i) = a.rows.place(x) { a.reveal(i); } cx.notify(); }))))
            .when_some(clock, |d, (c, yearless, slashed)| {
                let label = match c { Clock::ThisPc => "Clock: this PC", Clock::Utc => "Clock: UTC", Clock::Offset(_) => "Clock: set by hand" };
                d.child(chip("clock", label, c != Clock::ThisPc, VOLT, "This log doesn't say which time zone it uses. Click if it was written in UTC", cx.listener(|a, _, _, cx| { if let Tab::One(id) = a.tab && let Some(o) = a.logs.iter().find(|o| o.id == id) { let mut l = o.log.write().unwrap(); l.clock = if l.clock == Clock::ThisPc { Clock::Utc } else { Clock::ThisPc }; } a.cache.borrow_mut().clear(); a.wanted = a.picked; a.refresh(cx); })))
                    .when(yearless, |d| d.child(div().text_size(px(12.)).text_color(hue(MUTED, 1.)).child("Year worked out from the file date"))).when(slashed, |d| d.child(div().text_size(px(12.)).text_color(hue(MUTED, 1.)).child("Dates read as month first")))
            })
            .child(div().flex_1())
            .child(div().text_size(px(12.5)).truncate().map(|d| match (&self.wrong, found) {
                (Some(e), _) => d.text_color(hue(EMBER, 1.)).child(format!("Not a valid pattern: {e}")),
                (_, Some(n)) => d.text_color(hue(MUTED, 1.)).child(format!("{} of {}", commas(n), commas(total))),
                _ => d.text_color(hue(MUTED, 1.)).child(format!("{} entries", commas(total))),
            }))
    }

    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.rows.len();
        let first = self.top.floor() as usize;
        let count = self.height().ceil() as usize + 1;
        let shift = (self.top - self.top.floor()) as f32 * ROW;
        let lanes = self.tab == Tab::Timeline;
        let seen: Vec<(usize, At, Rc<Row>)> = (first..(first + count).min(n)).filter_map(|i| { let a = self.rows.at(i)?; Some((i, a, self.row(a)?)) }).collect();
        let parts = seen.iter().any(|r| !r.2.parts.component.is_empty());
        let days = self.shape.to - self.shape.from > 86_400_000 || self.shape.from == 0;
        let timed = seen.iter().any(|r| r.2.time.is_some()) || lanes;
        let fine = seen.iter().any(|r| r.2.fine);
        let fit = ((f32::from(self.area.get().size.width) - 110. - if days { 82. } else { 0. } - if timed { 100. } else { 0. } - if lanes { 162. } else { 0. } - if parts { if lanes { 122. } else { 152. } } else { 0. }) / 7.4).max(30.) as usize;
        let keep = self.area.clone();
        let me = cx.weak_entity();
        let bar = (n as f64 > self.height()).then(|| { let h = f32::from(self.area.get().size.height); let thumb = (h * (self.height() / n as f64) as f32).max(36.); (((h - thumb) as f64 * (self.top / self.lowest().max(1.))) as f32, thumb) });
        glass().flex_1().min_h_0().w_full().relative().overflow_hidden().id("list").role(Role::List).aria_label("Entries")
            .child(canvas(move |b, w, cx| { if keep.replace(b).size != b.size { let me = me.clone(); w.defer(cx, move |_, cx| { me.update(cx, |a, cx| { a.show(); cx.notify(); }).ok(); }); } }, |_, _, _, _| {}).absolute().inset_0().my(px(6.)))
            .child(div().absolute().left_0().right(px(12.)).top(px(6. - shift)).flex().flex_col().children(seen.iter().enumerate().map(|(k, (i, a, r))| {
                let (a, i) = (*a, *i);
                let c = hue_of(r.level);
                let bad = r.level >= Level::Warn;
                let mut line = String::with_capacity(200);
                // One line per entry: breaks and long runs of spaces close up. The panel below shows it as written.
                for c in r.parts.message.chars().take(if self.pattern.is_some() { 5000 } else { 900 }) { let c = if c.is_whitespace() { ' ' } else { c }; if c != ' ' || !line.ends_with("  ") { line.push(c); } }
                // A match past the edge pulls the line along, so what was searched for is always in view.
                if let Some(m) = self.pattern.as_ref().and_then(|p| p.find(line.as_bytes())) { let before = line.floor_char_boundary(m.start()); let n = line[..before].chars().count(); if n + 12 > fit { let cut = line.char_indices().nth(n.saturating_sub(fit / 3)).map(|c| c.0).unwrap_or(0); line = format!("… {}", &line[cut..]); } }
                if let Some((x, _)) = line.char_indices().nth(900) { line.truncate(x); }
                let hits: Vec<(Range<usize>, HighlightStyle)> = self.pattern.as_ref().map(|p| p.find_iter(line.as_bytes()).filter(|m| !m.is_empty() && line.is_char_boundary(m.start()) && line.is_char_boundary(m.end())).take(40).map(|m| (m.range(), HighlightStyle { background_color: Some(hue(EMBER, 0.38)), color: Some(hue(TEXT, 1.)), ..Default::default() })).collect()).unwrap_or_default();
                let new_day = days && r.time.is_some() && (k == 0 || seen[k - 1].2.time.map(|t| self.shown_time(t).div_euclid(86_400_000)) != r.time.map(|t| self.shown_time(t).div_euclid(86_400_000)));
                h_flex().id(("entry", i)).role(Role::ListItem).aria_label(SharedString::from(line.chars().take(90).collect::<String>())).test_support().w_full().h(px(ROW)).flex_shrink_0().pl(px(12.)).gap(px(12.)).text_size(px(13.))
                    .map(|d| if self.picked == Some(a) { d.bg(linear_gradient(90., linear_color_stop(hue(VOLT, 0.36), 0.), linear_color_stop(hue(VOLT, 0.12), 1.))) } else if bad { d.bg(hue(c, 0.075)).hover(|s| s.bg(hue(c, 0.14))) } else { d.hover(|s| s.bg(sheen(0.045))) })
                    .when(timed, |d| d.child(h_flex().flex_shrink_0().gap(px(8.)).font_family(MONO).text_size(px(12.)).text_color(hue(if r.own { MUTED } else { FAINT }, if r.own { 1. } else { 0.6 }))
                        .when(days, |d| d.child(div().w(px(74.)).text_color(hue(if new_day { TEXT } else { FAINT }, if new_day { 1. } else { 0. })).child(r.time.map(|t| clock(self.shown_time(t)).0).unwrap_or_default())))
                        .child(div().w(px(if fine { 88. } else { 62. })).child(r.time.map(|t| { let mut c = clock(self.shown_time(t)).1; if !r.fine { c.truncate(8); } c }).unwrap_or_default()))))
                    .when(lanes, |d| { let c = self.lane(a.log); d.child(h_flex().w(px(150.)).flex_shrink_0().child(twig(c, Twig::Middle, ROW)).child(div().min_w_0().truncate().text_size(px(12.)).text_color(hue(c, 1.)).child(self.logs.iter().find(|o| o.id == a.log).map(|o| o.name.clone()).unwrap_or_default()))) })
                    .child(div().w(px(58.)).flex_shrink_0().text_size(px(12.)).text_color(hue(c, if r.level == Level::Info { 0.65 } else { 1. })).child(r.level.label()))
                    .when(parts, |d| d.child(div().w(px(if lanes { 110. } else { 140. })).flex_shrink_0().truncate().text_size(px(12.)).text_color(hue(MUTED, 1.)).child(r.parts.component.clone())))
                    .child(div().flex_1().min_w_0().truncate().font_family(MONO).text_size(px(12.5)).text_color(hue(if r.level == Level::Debug { MUTED } else { TEXT }, 1.)).child(StyledText::new(line).with_highlights(hits)))
                    .on_click(cx.listener(move |a, _, w, cx| { a.picked = a.rows.at(i); a.follow = false; a.focus.focus(w, cx); cx.notify(); }))
            })))
            .when(n == 0, |d| d.child(h_flex().absolute().inset_0().justify_center().text_color(hue(MUTED, 1.)).child(if self.busy { "Reading" } else if self.query.is_all() { if lanes { "These logs carry no times, so they can't share a timeline." } else { "This log is empty. New lines show up here as they're written." } } else if self.wrong.is_some() { "Finish the pattern to search." } else { "Nothing matches." })))
            .when_some(bar, |d, (y, h)| d.child(div().id("scrollbar").absolute().right(px(2.)).top(px(6.)).bottom(px(6.)).w(px(10.)).on_mouse_down(MouseButton::Left, cx.listener(|a, e: &MouseDownEvent, _, cx| { a.drag = true; a.drag_to(e.position, cx); }))
                .child(div().absolute().right(px(2.)).top(px(y)).w(px(5.)).h(px(h)).rounded_full().bg(sheen(if self.drag { 0.5 } else { 0.26 })))))
            .on_scroll_wheel(cx.listener(|a, e: &ScrollWheelEvent, _, cx| { let d = e.delta.pixel_delta(px(ROW * 1.)); a.scroll(-f32::from(d.y) as f64 / ROW as f64, cx); }))
    }
    fn drag_to(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) { let b = self.area.get(); let f = f32::from(p.y - b.origin.y) / f32::from(b.size.height).max(1.); self.top = f.clamp(0., 1.) as f64 * self.lowest(); self.follow = false; cx.notify(); }

    fn detail(&self, tall: f32, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let a = self.picked?;
        let r = self.row(a)?;
        let o = self.logs.iter().find(|o| o.id == a.log)?;
        let l = o.log.read().unwrap();
        let whole = l.format.parts(&l.read(a.entry as usize, 256 << 10), &l.header);
        let (from, to) = l.span(a.entry as usize);
        let cut = to - from > 256 << 10;
        let found = codes(&whole.message);
        let mono = |s: String| div().font_family(MONO).text_size(px(12.5)).child(s);
        let mut facts = v_flex().gap(px(6.));
        if let Some(t) = r.time { let (d, mut c) = clock(self.shown_time(t)); if !r.fine { c.truncate(8); } facts = facts.child(fact("Time", mono(format!("{d} {c}{}", if self.utc { " UTC" } else { "" })))); if !r.own { facts = facts.child(fact("", div().text_color(hue(MUTED, 1.)).child("Shared from the line above that had one"))); } }
        if r.level != Level::None { facts = facts.child(fact("Level", div().text_color(hue(hue_of(r.level), 1.)).child(r.level.label()))); }
        if !whole.component.is_empty() { facts = facts.child(fact("Component", div().child(whole.component.clone()))); }
        facts = facts.child(fact("Log", div().child(o.name.clone()))).child(fact("Entry", div().child(commas(a.entry as usize + 1))));
        for (k, v) in whole.extra.iter().take(40) { facts = facts.child(h_flex().items_start().gap(px(12.)).text_size(px(13.)).child(div().w(px(92.)).flex_shrink_0().truncate().text_color(hue(MUTED, 1.)).child(k.clone())).child(div().flex_1().min_w_0().child(mono(v.chars().take(500).collect())))); }
        Some(glass().w_full().h(px(tall)).flex_shrink_0().overflow_hidden().flex()
            .child(v_flex().flex_1().min_w_0().h_full()
                .child(h_flex().w_full().h(px(42.)).flex_shrink_0().pl(px(16.)).pr(px(8.)).gap(px(6.)).child(div().text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Entry")).child(div().flex_1())
                    .when(self.logs.len() > 1 && self.tab != Tab::Timeline && r.time.is_some(), |d| d.child(Button::new("around").small().secondary().icon(IconName::Crosshair).label("What else happened then").tooltip("Show this moment across every open log").on_click(cx.listener(move |x, _, w, cx| { x.query.text.clear(); x.query.worst = None; x.search.update(cx, |s, cx| s.set_value("", w, cx)); x.asked(cx); x.go_tab(Tab::Timeline, cx); x.wanted = Some(a); }))))
                    .when(self.tab == Tab::Timeline, |d| d.child(Button::new("in-log").small().secondary().icon(IconName::FileText).label("Open in its log").on_click(cx.listener(move |x, _, _, cx| { x.go_tab(Tab::One(a.log), cx); x.wanted = Some(a); }))))
                    .child(Button::new("copy").small().ghost().icon(IconName::Copy).label("Copy").on_click(cx.listener(|a, _, w, cx| a.copy(w, cx)))))
                .child(div().flex_1().min_h_0().child(div().id("text").size_full().overflow_y_scrollbar().child(v_flex().px(px(16.)).pb(px(14.)).gap(px(10.))
                    .children(found.into_iter().map(|(c, t)| h_flex().items_start().gap(px(12.)).p(px(10.)).rounded(px(9.)).bg(hue(EMBER, 0.10)).border_1().border_color(hue(EMBER, 0.32)).text_size(px(13.)).child(div().flex_shrink_0().font_family(MONO).text_size(px(12.5)).text_color(hue(EMBER, 1.)).child(c)).child(div().flex_1().min_w_0().child(t))))
                    .child(div().w_full().font_family(MONO).text_size(px(12.5)).line_height(px(19.)).child(whole.message.replace('\r', "")))
                    .when(cut, |d| d.child(div().text_color(hue(MUTED, 1.)).child("Cut here at 256 KB. Copy gives you up to 1 MB of it.")))))))
            .child(div().w(px(330.)).h_full().flex_shrink_0().border_l_1().border_color(sheen(0.08)).child(div().id("facts").size_full().overflow_y_scrollbar().child(div().p(px(16.)).child(facts)))))
    }

    fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let known = on_this_pc();
        v_flex().flex_1().min_h_0().w_full().items_center().justify_center().gap(px(22.))
            .child(mark(Rune::Raidho, 64.)).child(div().text_size(px(24.)).font_weight(FontWeight::SEMIBOLD).child("Drop logs here"))
            .child(div().mt(px(-14.)).text_color(hue(MUTED, 1.)).child("Open one to read it. Open several to see them on one timeline."))
            .child(h_flex().gap(px(10.)).child(Button::new("w-files").primary().icon(IconName::FilePlus).label("Open files").on_click(cx.listener(|a, _, w, cx| a.ask_files(false, w, cx)))).child(Button::new("w-folder").secondary().icon(IconName::FolderPlus).label("Open a folder").on_click(cx.listener(|a, _, w, cx| a.ask_files(true, w, cx)))))
            .when(!known.is_empty(), |d| d.child(glass().mt(px(10.)).w(px(560.)).p(px(16.)).child(div().mb(px(8.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Already on this PC")).child({
                let n = known.len();
                v_flex().children(known.into_iter().enumerate().map(|(i, (label, p))| { let show = p.display().to_string(); h_flex().id(("known", i)).role(Role::Button).aria_label(label).test_support().w_full().h(px(32.)).rounded(px(6.)).cursor_pointer().hover(|s| s.bg(sheen(0.07))).child(twig(VOLT, if i + 1 == n { Twig::Last } else { Twig::Middle }, 32.)).child(div().w(px(210.)).flex_shrink_0().child(label)).child(div().flex_1().min_w_0().truncate().font_family(MONO).text_size(px(12.)).text_color(hue(FAINT, 1.)).child(show)).on_click(cx.listener(move |a, _, w, cx| a.open(vec![p.clone()], w, cx))) }))
            })))
    }

    fn status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let (size, done) = self.logs.iter().fold((0u64, 0u64), |a, o| { let l = o.log.read().unwrap(); (a.0 + l.size, a.1 + l.done) });
        let reading = done < size;
        let kind = match self.tab { Tab::One(id) => self.logs.iter().find(|o| o.id == id).map(|o| o.log.read().unwrap().format.name()), _ => None };
        let mb = |n: u64| if n >= 1 << 30 { format!("{:.1} GB", n as f64 / (1u64 << 30) as f64) } else if n >= 1 << 20 { format!("{:.1} MB", n as f64 / (1 << 20) as f64) } else { format!("{} KB", n.div_ceil(1024)) };
        let c = if reading { EMBER } else { NEW };
        h_flex().w_full().h(px(30.)).px(px(6.)).gap(px(8.)).text_size(px(12.)).text_color(hue(MUTED, 1.))
            .child(div().size(px(7.)).ml(px(6.)).rounded_full().bg(hue(c, 1.)).shadow(glow(c, 0.7)))
            .child(if self.logs.is_empty() { "Nothing open".to_string() } else if reading { format!("Reading {} of {}", mb(done), mb(size)) } else { format!("Watching {} {}, {}", self.logs.len(), if self.logs.len() == 1 { "log" } else { "logs" }, mb(size)) })
            .when_some(kind, |d, k| d.child(div().ml(px(8.)).child(format!("Read as {k}"))))
            .child(div().ml(px(8.)).child(Button::new("utc").ghost().xsmall().label(if self.utc { "Times in UTC" } else { "Times on this PC's clock" }).on_click(cx.listener(|a, _, _, cx| { a.utc = !a.utc; cx.notify(); }))))
            .child(div().flex_1()).child(concat!("RuneTrail ", env!("CARGO_PKG_VERSION"))).child(div().w(px(6.)))
    }
}

impl Focusable for RuneTrail { fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() } }
impl Render for RuneTrail {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let any = !self.logs.is_empty();
        let page = (self.height().floor() - 1.).max(1.);
        let rail = v_flex().w(px(84.)).h_full().flex_shrink_0().items_center().gap(px(6.)).pt(px(8.)).pb(px(8.))
            .child(rail_button("open", IconName::FilePlus, "Open", false, cx.listener(|a, _, w, cx| a.ask_files(false, w, cx))))
            .child(rail_button("folder", IconName::FolderPlus, "Folder", false, cx.listener(|a, _, w, cx| a.ask_files(true, w, cx))))
            .when(self.logs.len() > 1, |d| d.child(rail_button("timeline", IconName::Waypoints, "Timeline", self.tab == Tab::Timeline, cx.listener(|a, _, _, cx| a.go_tab(Tab::Timeline, cx)))))
            .child(div().flex_1())
            .when(any, |d| d.child(rail_button("follow", IconName::ArrowDownToLine, "Follow", self.follow, cx.listener(|a, _, _, cx| { a.follow = !a.follow; if a.follow { a.picked = None; } a.show(); cx.notify(); }))));
        let bar = TitleBar::new().h(px(52.)).child(h_flex().w_full().h_full().gap(px(10.)).pl(px(8.)).child(mark(Rune::Raidho, 24.)).child(div().w(px(150.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("RuneTrail")).child(div().flex_1())
            .when(any, |d| d.child(h_flex().w(px(520.)).flex_shrink(1.).min_w(px(220.)).gap(px(4.)).occlude().child(Input::new(&self.search).cleanable(true).aria_label("Search").rounded_full().bg(sheen(0.055)).prefix(Icon::new(IconName::Search).size(px(15.)).text_color(hue(MUTED, 1.))))
                .child(Button::new("prev").ghost().small().icon(IconName::ChevronUp).tooltip("Previous match (Shift+F3)").on_click(cx.listener(|a, _, w, cx| a.step(false, w, cx)))).child(Button::new("next").ghost().small().icon(IconName::ChevronDown).tooltip("Next match (F3)").on_click(cx.listener(|a, _, w, cx| a.step(true, w, cx))))))
            .child(div().flex_1()).child(div().w(px(120.))));
        let tall = (f32::from(w.viewport_size().height) * 0.283).clamp(150., 340.);
        let main = if any { v_flex().flex_1().min_w_0().h_full().gap(px(8.)).pr(px(14.)).child(self.tabs(cx)).child(self.strip(cx)).child(self.filters(cx)).child(self.list(cx)).children(self.detail(tall, cx)).child(self.status(cx)) } else { v_flex().flex_1().min_w_0().h_full().pr(px(14.)).child(self.welcome(cx)).child(self.status(cx)) };
        div().id("runetrail").key_context("RuneTrail").track_focus(&self.focus).size_full().relative().text_color(hue(TEXT, 1.))
            .on_action(cx.listener(|a, _: &OpenFiles, w, cx| a.ask_files(false, w, cx))).on_action(cx.listener(|a, _: &OpenFolder, w, cx| a.ask_files(true, w, cx)))
            .on_action(cx.listener(|a, _: &Find, w, cx| { a.search.update(cx, |s, cx| s.focus(w, cx)); w.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx); })).on_action(cx.listener(|a, _: &NextMatch, w, cx| a.step(true, w, cx))).on_action(cx.listener(|a, _: &PrevMatch, w, cx| a.step(false, w, cx)))
            .on_action(cx.listener(|a, _: &Copy, w, cx| a.copy(w, cx))).on_action(cx.listener(|a, _: &CloseTab, _, cx| if let Tab::One(id) = a.tab { a.close(id, cx) }))
            .on_action(cx.listener(|a, _: &NextTab, _, cx| { let mut all: Vec<Tab> = a.logs.iter().map(|o| Tab::One(o.id)).collect(); if all.len() > 1 { all.insert(0, Tab::Timeline); } if let Some(i) = all.iter().position(|t| *t == a.tab) { let t = all[(i + 1) % all.len()]; a.go_tab(t, cx); } }))
            .on_action(cx.listener(|a, _: &ShowTimeline, _, cx| if a.logs.len() > 1 { a.go_tab(Tab::Timeline, cx) }))
            .on_action(cx.listener(|a, _: &Up, _, cx| a.move_by(-1, cx))).on_action(cx.listener(|a, _: &Down, _, cx| a.move_by(1, cx)))
            .on_action(cx.listener(move |a, _: &PageUp, _, cx| a.move_by(-(page as isize), cx))).on_action(cx.listener(move |a, _: &PageDown, _, cx| a.move_by(page as isize, cx)))
            .on_action(cx.listener(|a, _: &Top, _, cx| a.go(0, cx))).on_action(cx.listener(|a, _: &Bottom, _, cx| { a.picked = None; a.follow = true; a.show(); cx.notify(); }))
            .on_action(cx.listener(|a, _: &Deselect, _, cx| { a.picked = None; cx.notify(); }))
            .on_mouse_move(cx.listener(|a, e: &MouseMoveEvent, _, cx| if a.drag { if e.dragging() { a.drag_to(e.position, cx) } else { a.drag = false; cx.notify(); } })).on_mouse_up(MouseButton::Left, cx.listener(|a, _, _, cx| if a.drag { a.drag = false; cx.notify(); }))
            .on_drop(cx.listener(|a, p: &ExternalPaths, w, cx| a.open(p.paths().to_vec(), w, cx)))
            .child(ambient()).child(v_flex().size_full().relative().child(bar).child(h_flex().flex_1().min_h_0().w_full().items_start().child(rail).child(main)))
    }
}

pub fn run() {
    gpui_kit::application().with_assets(RuneAssets).run(|cx| {
        gpui_kit::init(cx);
        apply(cx);
        let here = Some("RuneTrail");
        cx.bind_keys([
            KeyBinding::new("ctrl-o", OpenFiles, None), KeyBinding::new("ctrl-shift-o", OpenFolder, None), KeyBinding::new("ctrl-f", Find, None), KeyBinding::new("f3", NextMatch, None), KeyBinding::new("shift-f3", PrevMatch, None), KeyBinding::new("ctrl-w", CloseTab, None), KeyBinding::new("ctrl-tab", NextTab, None), KeyBinding::new("ctrl-t", ShowTimeline, None),
            KeyBinding::new("ctrl-c", Copy, here), KeyBinding::new("up", Up, here), KeyBinding::new("down", Down, here), KeyBinding::new("pageup", PageUp, here), KeyBinding::new("pagedown", PageDown, here), KeyBinding::new("home", Top, here), KeyBinding::new("end", Bottom, here), KeyBinding::new("escape", Deselect, here),
        ]);
        cx.on_window_closed(|cx, _| if cx.windows().is_empty() { cx.quit() }).detach();
        let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
        let options = window_options("RuneTrail", cx);
        // Opening can raise a notice, which needs the finished window, so it waits for that.
        gpui_kit::open_window(options, cx, move |window, cx| cx.new(|cx| { let a = RuneTrail::new(window, cx); if !paths.is_empty() { cx.defer_in(window, move |a: &mut RuneTrail, w, cx| a.open(paths, w, cx)); } a })).detach();
        cx.activate(true);
    });
}
