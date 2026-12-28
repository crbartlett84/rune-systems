use gpui_kit::component::{Icon, Sizable as _, Disableable as _, TitleBar, WindowExt as _, button::{Button, ButtonVariant, ButtonVariants as _}, h_flex, input::{Input, InputEvent, InputState}, notification::Notification, scroll::ScrollableElement as _, v_flex};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rune_ui::*;
use rune_win::certs::{self, Revoked, Verdict};
use runevault::{cert::*, der::civil, key::*, make::{self, Ask}, store::*};
use std::{cell::Cell, path::{Path, PathBuf}, rc::Rc, sync::Arc, time::{Duration, SystemTime, UNIX_EPOCH}};
use zeroize::Zeroizing;

actions!(runevault, [OpenFiles, OpenFolder, Create, SaveAs, Find, CloseTab, NextTab, Up, Down, PageUp, PageDown, Top, Bottom, Back]);

const ROW: f32 = 30.;
const DAY: i64 = 86_400_000;
const SLOTS: usize = 104;
/// Windows' own stores worth showing: who it belongs to, its name in Windows, ours, and what it is.
const STORES: [(bool, &str, &str, &str); 4] = [(false, "My", "Personal, yours", "Certificates that belong to you"), (true, "My", "Personal, this PC", "Certificates that belong to this PC"), (true, "CA", "Intermediates", "Signers between a root and a certificate"), (true, "Root", "Trusted roots", "Who this PC trusts")];

#[derive(Clone, PartialEq)]
enum From { File(PathBuf), Windows(usize), Made }
struct Source { id: u16, name: String, from: From, format: String, items: Vec<Item>, notes: Vec<String>, /** A password would show more. */ locked: bool, unsaved: bool }
#[derive(Clone, Copy, PartialEq)]
enum Tab { All, One(u16) }
type At = (u16, usize);
#[derive(Clone, Copy, PartialEq)]
enum Show { Expired, Soon, Keys, Signers }
#[derive(Clone, Copy, PartialEq)]
enum Kind { Own, Ca, Request }
#[derive(Clone, PartialEq)]
enum Form { Unlock(u16), Create { kind: Kind, key: Make, by: Option<At>, days: i64 }, Sign { req: At, by: Option<At>, days: i64 }, Save { what: Vec<At>, how: Save, chain: bool, bare: bool } }
struct Fields { name: Entity<InputState>, sans: Entity<InputState>, org: Entity<InputState>, country: Entity<InputState>, pass: Entity<InputState>, again: Entity<InputState> }

pub struct RuneVault {
    sources: Vec<Source>, next_id: u16, tab: Tab, rows: Vec<(At, usize)>, tree: bool, show: Option<Show>, text: String, top: f64, picked: Vec<At>,
    known: Vec<Option<Vec<Item>>>, form: Option<Form>, fields: Option<Fields>, wrong: Option<String>, busy: Option<&'static str>, verdict: Option<(String, Result<Verdict, String>, bool)>, checking: bool, leaving: bool,
    area: Rc<Cell<Bounds<Pixels>>>, chart: Rc<Cell<Bounds<Pixels>>>, drag: bool, bar: ScrollHandle, search: Entity<InputState>, focus: FocusHandle, _subs: Vec<Subscription>,
}

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }
fn plural(n: i64, one: &str) -> String { if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") } }
fn span(ms: i64) -> String { let d = ms / DAY; if d < 1 { "less than a day".into() } else if d < 90 { plural(d, "day") } else if d < 730 { plural((d + 5) / 30, "month") } else { plural((d + 20) / 365, "year") } }
fn left(c: &Cert) -> String { let n = now(); if c.from > n { format!("Starts in {}", span(c.from - n)) } else if c.to < n { format!("Expired {} ago", span(n - c.to)) } else { format!("{} left", span(c.to - n)) } }
fn urgency(c: &Cert) -> u32 { let d = c.to - now(); if d < 0 { GONE } else if d < 30 * DAY { EMBER } else if d < 90 * DAY { TEXT } else { MUTED } }
fn moment(ms: i64) -> String { let (y, m, d, h, i, _) = civil(ms); format!("{y:04}-{m:02}-{d:02} {h:02}:{i:02} UTC") }
fn spaced(h: &str) -> String { h.as_bytes().chunks(2).map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(":") }
fn windows_store(i: usize) -> Vec<Item> {
    certs::list(STORES[i].0, STORES[i].1).unwrap_or_default().into_iter().filter_map(|s| Some(Item { alias: s.friendly, what: What::Cert(Arc::new(Cert::read(&s.der)?)), key: None, held: s.held })).collect()
}
const KINDS: [&str; 18] = ["pem", "crt", "cer", "der", "pfx", "p12", "jks", "jceks", "keystore", "truststore", "ks", "p7b", "p7c", "csr", "req", "p10", "key", "p8"];
fn files_in(dir: &Path) -> Vec<PathBuf> {
    fn walk(d: &Path, deep: usize, out: &mut Vec<PathBuf>) { let Ok(r) = std::fs::read_dir(d) else { return }; for e in r.flatten() { if out.len() >= 400 { return; } let p = e.path(); let Ok(t) = e.file_type() else { continue }; if t.is_dir() { if deep > 0 { walk(&p, deep - 1, out); } } else if t.is_file() && (p.extension().is_some_and(|x| KINDS.iter().any(|k| x.eq_ignore_ascii_case(k))) || p.file_name().is_some_and(|n| n == "cacerts")) { out.push(p); } } }
    let mut v = vec![]; walk(dir, 4, &mut v); v.sort(); v
}
fn load(p: &Path, password: Option<&str>) -> Result<Opened, OpenErr> {
    let bad = |e: std::io::Error| OpenErr::Bad(match e.kind() { std::io::ErrorKind::NotFound => "It isn't there any more.".into(), std::io::ErrorKind::PermissionDenied => "Windows won't let you read it.".into(), _ => format!("It couldn't be read: {e}") });
    if std::fs::metadata(p).map_err(bad)?.len() > 64 << 20 { return Err(OpenErr::Bad("It's far too big to be a keystore.".into())); }
    let b = Zeroizing::new(std::fs::read(p).map_err(bad)?); open(&b, password)
}
fn short(p: &Path) -> String { p.file_name().unwrap_or_default().to_string_lossy().into_owned() }

impl RuneVault {
    fn new(w: &mut Window, cx: &mut Context<Self>) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx).placeholder("Search names, signers, serials and fingerprints"));
        let subs = vec![cx.subscribe_in(&search, w, |a: &mut Self, s, e: &InputEvent, _, cx| if let InputEvent::Change = e { a.text = s.read(cx).value().trim().to_lowercase(); a.arrange(cx); })];
        cx.spawn(async move |this, cx| { for i in 0..STORES.len() { let v = cx.background_executor().spawn(async move { windows_store(i) }).await; if this.update(cx, |a, cx| { a.known[i] = Some(v); cx.notify(); }).is_err() { return; } } }).detach();
        // Days pass while a window stays open.
        cx.spawn(async move |this, cx| loop { cx.background_executor().timer(Duration::from_secs(1800)).await; if this.update(cx, |a, cx| a.arrange(cx)).is_err() { break; } }).detach();
        let me = cx.weak_entity();
        w.on_window_should_close(cx, move |w, cx| me.update(cx, |a, cx| a.may_leave(w, cx)).unwrap_or(true));
        let focus = cx.focus_handle(); focus.focus(w, cx);
        Self { sources: vec![], next_id: 0, tab: Tab::All, rows: vec![], tree: false, show: None, text: String::new(), top: 0., picked: vec![], known: vec![None; STORES.len()], form: None, fields: None, wrong: None, busy: None, verdict: None, checking: false, leaving: false, area: Default::default(), chart: Default::default(), drag: false, bar: ScrollHandle::new(), search, focus, _subs: subs }
    }
    fn may_leave(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.leaving || !self.sources.iter().any(|s| s.unsaved) { return true; }
        let me = cx.weak_entity();
        w.open_alert_dialog(cx, move |d, _, _| { let me = me.clone(); sheet(d).title("Close without saving?").description("You made something here that isn't saved. Its private key exists nowhere else, so it will be gone for good.").show_cancel(true).cancel_text("Keep open").ok_text("Close and lose it").ok_variant(ButtonVariant::Danger).on_ok(move |_, w, cx| { me.update(cx, |a, _| a.leaving = true).ok(); w.remove_window(); true }) });
        false
    }

    // Finding things
    fn source(&self, id: u16) -> Option<&Source> { self.sources.iter().find(|s| s.id == id) }
    fn item(&self, a: At) -> Option<&Item> { self.source(a.0)?.items.get(a.1) }
    fn everything(&self) -> impl Iterator<Item = (At, &Item)> { self.sources.iter().flat_map(|s| s.items.iter().enumerate().map(move |(i, x)| ((s.id, i), x))) }
    /// Its own key, or one open in another file that fits it.
    fn key_of(&self, i: &Item) -> Option<Arc<Key>> { i.key.clone().or_else(|| if i.spki().is_empty() { None } else { self.everything().find(|(_, x)| x.key.is_some() && x.spki() == i.spki()).and_then(|(_, x)| x.key.clone()) }) }
    /// Every certificate that could sit above another, the PC's own included.
    fn pool(&self) -> Vec<Arc<Cert>> { let mut v: Vec<Arc<Cert>> = self.everything().filter_map(|(_, i)| i.cert().cloned()).collect(); for i in [2, 3] { if let Some(k) = &self.known[i] { v.extend(k.iter().filter_map(|i| i.cert().cloned())); } } v }
    /// Certificates here that can sign, with their keys.
    fn signers(&self) -> Vec<At> { let mut seen: Vec<String> = vec![]; self.everything().filter(|(_, i)| i.cert().is_some_and(|c| c.x.ca && c.to > now()) && self.key_of(i).is_some_and(|k| k.can_sign())).filter(|(_, i)| { let h = i.cert().unwrap().sha256.clone(); if seen.contains(&h) { false } else { seen.push(h); true } }).map(|x| x.0).collect() }
    /// A lone key whose certificate is open in another file. That row already carries it.
    fn spoken_for(&self, i: &Item) -> bool { matches!(i.what, What::Key) && !i.spki().is_empty() && self.everything().any(|(_, x)| !matches!(x.what, What::Key) && x.spki() == i.spki()) }
    fn matches(&self, s: &Source, i: &Item) -> bool {
        let n = now();
        if self.tab == Tab::All && self.spoken_for(i) { return false; }
        let ok = match self.show { None => true, Some(Show::Expired) => i.cert().is_some_and(|c| c.to < n), Some(Show::Soon) => i.cert().is_some_and(|c| c.to >= n && c.to < n + 90 * DAY), Some(Show::Keys) => i.held || self.key_of(i).is_some(), Some(Show::Signers) => i.cert().is_some_and(|c| c.x.ca) };
        if !ok { return false; }
        if self.text.is_empty() { return true; }
        let has = |t: &str| t.to_lowercase().contains(&self.text);
        let bare: String = self.text.chars().filter(|c| !matches!(c, ':' | ' ' | '-')).collect();
        has(&i.title()) || has(&i.alias) || has(&s.name) || match &i.what { What::Cert(c) => has(&full(&c.subject)) || has(&full(&c.issuer)) || c.x.sans.iter().any(|s| has(s)) || bare.len() > 3 && [&c.serial, &c.sha1, &c.sha256].iter().any(|h| h.to_lowercase().contains(&bare)), What::Req(r) => has(&full(&r.subject)) || r.x.sans.iter().any(|s| has(s)), What::Key => false }
    }
    /// Works out which rows show, and in what order.
    fn arrange(&mut self, cx: &mut Context<Self>) {
        let n = now();
        let mut v: Vec<(At, usize)> = self.sources.iter().filter(|s| self.tab == Tab::All || self.tab == Tab::One(s.id)).flat_map(|s| s.items.iter().enumerate().filter(|(_, i)| self.matches(s, i)).map(move |(k, _)| ((s.id, k), 0))).collect();
        // What runs out next comes first. What ran out long ago goes last.
        let rank = |a: &At| { let i = self.item(*a).unwrap(); match i.cert() { Some(c) if c.to < n - 90 * DAY => (2, -c.to), Some(c) => (1, c.to), None => (if self.item(*a).is_some_and(|i| i.req().is_some()) { 0 } else { 3 }, 0) } };
        v.sort_by_key(|(a, _)| rank(a));
        if self.tree {
            let all: Vec<At> = v.iter().map(|x| x.0).collect();
            let cert = |a: &At| self.item(*a).and_then(|i| i.cert());
            let parent = |a: &At| cert(a).filter(|c| !c.is_root()).and_then(|c| all.iter().position(|b| cert(b).is_some_and(|p| p.sha256 != c.sha256 && c.issuer_raw == p.subject_raw && c.signed_by(p) != Some(false))));
            let up: Vec<Option<usize>> = all.iter().map(parent).collect();
            let mut out = vec![]; let mut done = vec![false; all.len()];
            fn walk(i: usize, deep: usize, up: &[Option<usize>], all: &[At], done: &mut [bool], out: &mut Vec<(At, usize)>) { if done[i] { return; } done[i] = true; out.push((all[i], deep)); if deep < 12 { for k in 0..up.len() { if up[k] == Some(i) { walk(k, deep + 1, up, all, done, out); } } } }
            for i in 0..all.len() { if up[i].is_none() { walk(i, 0, &up, &all, &mut done, &mut out); } }
            for i in 0..all.len() { walk(i, 0, &up, &all, &mut done, &mut out); }
            v = out;
        }
        self.rows = v;
        let live: Vec<At> = self.picked.iter().copied().filter(|p| self.rows.iter().any(|r| r.0 == *p)).collect(); self.picked = live;
        self.top = self.top.clamp(0., self.lowest()); cx.notify();
    }
    fn height(&self) -> f64 { (f32::from(self.area.get().size.height) / ROW) as f64 }
    fn lowest(&self) -> f64 { (self.rows.len() as f64 - self.height().floor()).max(0.) }
    fn reveal(&mut self, i: usize) { let (i, h) = (i as f64, self.height().floor()); if i < self.top || i > self.top + h - 1. { self.top = (i - (h / 2.).floor()).clamp(0., self.lowest()); } }
    fn pick(&mut self, i: usize, more: bool, cx: &mut Context<Self>) {
        let Some((a, _)) = self.rows.get(i).copied() else { return };
        if more { if let Some(k) = self.picked.iter().position(|p| *p == a) { self.picked.remove(k); } else { self.picked.push(a); } } else { self.picked = vec![a]; }
        self.reveal(i); self.verdict = None; self.look(false, cx); cx.notify();
    }
    fn move_by(&mut self, by: isize, cx: &mut Context<Self>) { if self.rows.is_empty() || self.form.is_some() { return; } let at = self.picked.last().and_then(|p| self.rows.iter().position(|r| r.0 == *p)); let i = at.map_or(0, |i| (i as isize + by).clamp(0, self.rows.len() as isize - 1) as usize); self.pick(i, false, cx); }
    /// Asks Windows whether it trusts the picked certificate.
    fn look(&mut self, online: bool, cx: &mut Context<Self>) {
        let [a] = self.picked[..] else { return }; let Some(c) = self.item(a).and_then(|i| i.cert()).cloned() else { return };
        let extra: Vec<Vec<u8>> = self.everything().filter_map(|(_, i)| i.cert().filter(|c| c.x.ca).map(|c| c.der.clone())).collect();
        self.checking = online; let id = c.sha256.clone();
        cx.spawn(async move |this, cx| { let v = cx.background_executor().spawn(async move { certs::trust(&c.der, &extra, online) }).await; this.update(cx, |a, cx| { let same = matches!(a.picked[..], [p] if a.item(p).and_then(|i| i.cert()).is_some_and(|c| c.sha256 == id)); if online { a.checking = false; } if same && (online || a.verdict.is_none()) { a.verdict = Some((id, v, online)); } cx.notify(); }).ok(); }).detach();
    }

    // Opening
    fn add(&mut self, name: String, from: From, mut o: Opened, cx: &mut Context<Self>) -> u16 {
        for i in o.items.iter_mut().filter(|i| matches!(i.what, What::Key) && i.alias.is_empty()) { i.alias = name.clone(); }
        let id = self.next_id; self.next_id += 1;
        self.sources.push(Source { id, name, from, format: o.format.into(), items: o.items, notes: o.notes, locked: o.locked, unsaved: false });
        let file = |p: &Path| short(p); let all: Vec<String> = self.sources.iter().map(|s| if let From::File(p) = &s.from { file(p) } else { s.name.clone() }).collect();
        for (s, n) in self.sources.iter_mut().zip(&all) { if let From::File(p) = &s.from { s.name = if all.iter().filter(|x| *x == n).count() > 1 { format!("{}\\{n}", p.parent().map(file).unwrap_or_default()) } else { n.clone() }; } }
        self.arrange(cx); id
    }
    pub fn open(&mut self, paths: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        let one = paths.len() == 1 && !paths[0].is_dir(); let (mut added, mut bad) = (vec![], vec![]);
        for p in paths { let dir = p.is_dir(); let list = if dir { files_in(&p) } else { vec![p.clone()] }; if dir && list.is_empty() { w.push_notification(Notification::info(format!("No certificates or keystores found in {}.", p.display())), cx); }
            for f in list {
                if let Some(s) = self.sources.iter().find(|s| s.from == From::File(f.clone())) { added.push(s.id); continue; }
                // Java's own default, printed in its manual, so no secret.
                let first = load(&f, None);
                let r = if matches!(first, Err(OpenErr::Password)) || first.as_ref().is_ok_and(|o| o.locked) { match load(&f, Some("changeit")) { Ok(mut o) if !o.locked => { o.notes.push("Opened with Java's standard password, \"changeit\".".into()); Ok(o) } _ => first } } else { first };
                match r {
                    Ok(o) => added.push(self.add(short(&f), From::File(f), o, cx)),
                    Err(OpenErr::Password) => added.push(self.add(short(&f), From::File(f), Opened { locked: true, format: "Locked", ..Default::default() }, cx)),
                    Err(OpenErr::Bad(m)) => bad.push((short(&f), m)),
                }
            }
        }
        if bad.len() > 3 { w.push_notification(Notification::error(format!("{} files couldn't be opened, {} among them: {}", bad.len(), bad[0].0, bad[0].1)), cx); } else { for (n, m) in bad { w.push_notification(Notification::error(format!("{n}: {m}")), cx); } }
        if let Some(id) = added.last().copied() { self.go_tab(if added.len() > 1 { Tab::All } else { Tab::One(id) }, cx); if one && self.source(id).is_some_and(|s| s.locked) { self.show_form(Form::Unlock(id), w, cx); } else if one && self.rows.len() == 1 { self.pick(0, false, cx); } }
        cx.notify();
    }
    fn open_windows(&mut self, which: &[usize], cx: &mut Context<Self>) {
        let mut last = None;
        for i in which { if let Some(s) = self.sources.iter().find(|s| s.from == From::Windows(*i)) { last = Some(s.id); continue; } let Some(v) = self.known[*i].clone() else { continue }; if v.is_empty() && which.len() > 1 { continue; } last = Some(self.add(STORES[*i].2.into(), From::Windows(*i), Opened { items: v, format: "Windows store", ..Default::default() }, cx)); }
        if let Some(id) = last { self.go_tab(if which.len() > 1 { Tab::All } else { Tab::One(id) }, cx); }
    }
    fn ask_files(&mut self, folder: bool, w: &mut Window, cx: &mut Context<Self>) {
        let r = cx.prompt_for_paths(PathPromptOptions { files: !folder, directories: folder, multiple: true, prompt: None });
        cx.spawn_in(w, async move |this, cx| { if let Ok(Ok(Some(p))) = r.await { this.update_in(cx, |a, w, cx| a.open(p, w, cx)).ok(); } }).detach();
    }
    fn close(&mut self, id: u16, w: &mut Window, cx: &mut Context<Self>) {
        if self.source(id).is_some_and(|s| s.unsaved) {
            let me = cx.weak_entity();
            w.open_alert_dialog(cx, move |d, _, _| { let me = me.clone(); sheet(d).title("Close without saving?").description("What you made here isn't saved. Its private key exists nowhere else, so it will be gone for good.").show_cancel(true).cancel_text("Keep it").ok_text("Close and lose it").ok_variant(ButtonVariant::Danger).on_ok(move |_, w, cx| { me.update(cx, |a, cx| { if let Some(s) = a.sources.iter_mut().find(|s| s.id == id) { s.unsaved = false; } a.close(id, w, cx) }).ok(); true }) });
            return;
        }
        let Some(i) = self.sources.iter().position(|s| s.id == id) else { return }; self.sources.remove(i); self.picked.clear(); self.verdict = None;
        if self.tab == Tab::One(id) { self.tab = if self.sources.len() == 1 { Tab::One(self.sources[0].id) } else { Tab::All }; } self.top = 0.; self.arrange(cx);
    }
    fn go_tab(&mut self, t: Tab, cx: &mut Context<Self>) { if self.tab != t { self.tab = t; self.top = 0.; } if let Some(i) = self.sources.iter().position(|s| Tab::One(s.id) == t) { self.bar.scroll_to_item(i + usize::from(self.sources.len() > 1)); } self.arrange(cx); }

    // Forms
    fn show_form(&mut self, f: Form, w: &mut Window, cx: &mut Context<Self>) {
        let mut field = |hint: &'static str, secret: bool| cx.new(|cx| InputState::new(w, cx).placeholder(hint).masked(secret));
        let fields = Fields { name: field(match &f { Form::Create { kind: Kind::Ca, .. } => "Home Lab CA", _ => "server.example.com" }, false), sans: field("www.example.com, 192.168.1.10", false), org: field("Optional", false), country: field("CA", false), pass: field("", true), again: field("", true) };
        let first = match &f { Form::Create { .. } => Some(&fields.name), Form::Unlock(_) => Some(&fields.pass), Form::Save { how, .. } if how.has_key() => Some(&fields.pass), _ => None };
        if let Some(e) = first { e.update(cx, |s, cx| s.focus(w, cx)); } else { self.focus.focus(w, cx); }
        for e in [&fields.pass, &fields.again, &fields.name] { cx.subscribe_in(e, w, |a: &mut Self, _, e: &InputEvent, w, cx| match e { InputEvent::PressEnter { .. } => a.go(w, cx), InputEvent::Change => { a.wrong = None; cx.notify(); } _ => {} }).detach(); }
        self.fields = Some(fields); self.wrong = None; self.form = Some(f); cx.notify();
    }
    fn hide_form(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if let Some(f) = &self.fields { for e in [&f.pass, &f.again] { e.update(cx, |s, cx| s.set_value("", w, cx)); } }
        self.form = None; self.fields = None; self.wrong = None; self.focus.focus(w, cx); cx.notify();
    }
    fn start_create(&mut self, w: &mut Window, cx: &mut Context<Self>) { let by = self.signers().first().copied(); self.show_form(Form::Create { kind: Kind::Own, key: Make::P256, by, days: 365 }, w, cx); }
    fn start_save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let what = self.picked.clone(); if what.is_empty() { return; }
        let keys = what.iter().filter(|a| self.item(**a).is_some_and(|i| self.key_of(i).is_some())).count(); let certs = what.iter().filter(|a| self.item(**a).is_some_and(|i| i.cert().is_some())).count();
        let how = if certs > 0 && keys > 0 { Save::Pfx } else if certs == 0 && keys > 0 && what.iter().all(|a| self.item(*a).is_some_and(|i| i.req().is_none())) { Save::Key } else { Save::Pem };
        self.show_form(Form::Save { what, how, chain: true, bare: false }, w, cx);
    }
    /// The formats that make sense for these.
    fn formats(&self, what: &[At]) -> Vec<Save> {
        let items: Vec<&Item> = what.iter().filter_map(|a| self.item(*a)).collect(); let keys = items.iter().any(|i| self.key_of(i).is_some()); let certs = items.iter().any(|i| i.cert().is_some()); let reqs = items.iter().any(|i| i.req().is_some());
        let mut v = vec![]; if certs && keys { v.push(Save::Pfx); v.push(Save::Both); } if certs || reqs { v.push(Save::Pem); if items.len() == 1 { v.push(Save::Der); } } if certs { v.push(Save::P7b); if !keys { v.push(Save::Pfx); } v.push(Save::Jks); v.push(Save::PfxOld); } if keys { v.push(Save::Key); } v
    }
    fn go(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.busy.is_some() { return; }
        let (Some(f), Some(x)) = (self.form.clone(), &self.fields) else { return }; let get = |e: &Entity<InputState>| e.read(cx).value().to_string(); let pass = Zeroizing::new(get(&x.pass));
        match f {
            Form::Unlock(id) => {
                let Some(From::File(p)) = self.source(id).map(|s| s.from.clone()) else { return }; self.busy = Some("Opening it"); cx.notify();
                cx.spawn_in(w, async move |this, cx| { let r = cx.background_executor().spawn(async move { load(&p, Some(&pass)) }).await; this.update_in(cx, |a, w, cx| { a.busy = None; match r {
                    Ok(o) => { if let Some(s) = a.sources.iter_mut().find(|s| s.id == id) { s.items = o.items; for i in s.items.iter_mut().filter(|i| matches!(i.what, What::Key) && i.alias.is_empty()) { i.alias = s.name.clone(); } s.notes = o.notes; s.format = o.format.into(); s.locked = false; } a.hide_form(w, cx); a.picked.clear(); a.arrange(cx); if a.rows.len() == 1 { a.pick(0, false, cx); } }
                    Err(OpenErr::Password) => { a.wrong = Some("That isn't the password.".into()); if let Some(f) = &a.fields { f.pass.update(cx, |s, cx| { s.set_value("", w, cx); s.focus(w, cx); }); } }
                    Err(OpenErr::Bad(m)) => a.wrong = Some(m),
                } cx.notify(); }).ok(); }).detach();
            }
            Form::Create { kind, key, by, days } => {
                let ask = Ask { name: get(&x.name), sans: get(&x.sans), org: get(&x.org), country: get(&x.country), days, ca: kind == Kind::Ca, ..Default::default() };
                if ask.name.trim().is_empty() { self.wrong = Some("Give it a name.".into()); cx.notify(); return; }
                let by = by.filter(|_| kind != Kind::Request).and_then(|a| { let i = self.item(a)?; Some((i.cert()?.clone(), self.key_of(i)?)) });
                self.busy = Some("Making the key"); cx.notify();
                cx.spawn_in(w, async move |this, cx| {
                    let r = cx.background_executor().spawn(async move {
                        let k = Key::make(key)?;
                        let what = if kind == Kind::Request { What::Req(Arc::new(Req::read(&make::request(&ask, &k)?).ok_or("Couldn't read back the new request.")?)) } else { What::Cert(Arc::new(Cert::read(&make::certificate(&ask, &k, by.as_ref().map(|b| (&*b.0, &*b.1)), now())?).ok_or("Couldn't read back the new certificate.")?)) };
                        Ok::<Item, String>(Item { alias: String::new(), what, key: Some(Arc::new(k)), held: false })
                    }).await;
                    this.update_in(cx, |a, w, cx| { a.busy = None; match r { Ok(i) => a.made(i, true, w, cx), Err(m) => a.wrong = Some(m) } cx.notify(); }).ok();
                }).detach();
            }
            Form::Sign { req, by, days } => {
                let r = (|| { let r = self.item(req).and_then(|i| i.req()).ok_or("That request isn't open any more.")?.clone(); let i = by.and_then(|b| self.item(b)).ok_or("Pick who signs it.")?; let k = self.key_of(i).ok_or("The signer's key isn't open.")?; make::sign(&r, days, i.cert().ok_or("Pick who signs it.")?, &k, now()).map(|d| Cert::read(&d)) })();
                match r { Ok(Some(c)) => self.made(Item { alias: String::new(), what: What::Cert(Arc::new(c)), key: None, held: false }, false, w, cx), Ok(None) => self.wrong = Some("Couldn't read back the new certificate.".into()), Err(m) => self.wrong = Some(m) } cx.notify();
            }
            Form::Save { what, how, chain: up, bare } => {
                let pass = if how.has_key() && !(bare && !how.needs_password()) { if pass.is_empty() { self.wrong = Some(if how.needs_password() { "Give it a password." } else { "Give it a password, or turn on \"No password\"." }.into()); cx.notify(); return; } if *pass != get(&x.again) { self.wrong = Some("The two passwords don't match.".into()); cx.notify(); return; } pass } else { Zeroizing::new(String::new()) };
                let pool = if up { self.pool() } else { vec![] };
                let mut items: Vec<Item> = what.iter().filter_map(|a| self.item(*a).cloned()).collect(); for i in &mut items { i.key = self.key_of(i); }
                let base: String = items.first().map(|i| i.title()).unwrap_or_default().replace("*", "wildcard").chars().map(|c| if c.is_alphanumeric() || "._- ".contains(c) { c } else { '_' }).take(80).collect();
                let name = format!("{}.{}", if items.len() > 1 { "certificates".to_string() } else { base }, if items.iter().all(|i| i.req().is_some()) && how == Save::Pem { "csr" } else { how.ext() });
                let dir = self.source(what[0].0).and_then(|s| if let From::File(p) = &s.from { p.parent().map(|p| p.to_path_buf()) } else { None }).or_else(|| std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Documents"))).unwrap_or_default();
                let ask = cx.prompt_for_new_path(&dir, Some(&name));
                cx.spawn_in(w, async move |this, cx| {
                    let Ok(Ok(Some(p))) = ask.await else { return }; this.update(cx, |a, cx| { a.busy = Some("Saving"); cx.notify(); }).ok();
                    let to = p.clone();
                    let r = cx.background_executor().spawn(async move {
                        let outs: Vec<Out> = items.iter().map(|i| Out { item: i, chain: i.cert().map(|c| chain(c, &pool)).unwrap_or_default() }).collect();
                        let b = save(&outs, how, &pass, now())?;
                        // Prove it opens before it replaces anything.
                        open(&b, Some(&pass)).map_err(|_| "What was about to be saved didn't open again, so nothing was written.".to_string())?;
                        let t = to.with_extension(format!("{}.part", to.extension().unwrap_or_default().to_string_lossy()));
                        let bad = |e: std::io::Error| format!("Couldn't save there: {e}");
                        std::fs::write(&t, &b).and_then(|_| std::fs::rename(&t, &to)).map_err(|e| { std::fs::remove_file(&t).ok(); bad(e) })
                    }).await;
                    this.update_in(cx, |a, w, cx| { a.busy = None; match r { Ok(()) => {
                        let whole = how.has_key() || what.iter().all(|x| a.item(*x).is_some_and(|i| i.key.is_none()));
                        for s in a.sources.iter_mut().filter(|s| s.unsaved) { if whole && (0..s.items.len()).all(|i| what.contains(&(s.id, i))) { s.unsaved = false; } }
                        let left = !whole && what.iter().any(|x| a.source(x.0).is_some_and(|s| s.unsaved));
                        a.hide_form(w, cx); w.push_notification(Notification::success(format!("Saved {}.{}", short(&p), if left { " Its private key isn't in that file. Save the key too before you close." } else { "" })), cx); } Err(m) => a.wrong = Some(m) } cx.notify(); }).ok();
                }).detach();
            }
        }
    }
    /// Something new. It lives in a tab of its own until it is saved.
    fn made(&mut self, i: Item, unsaved: bool, w: &mut Window, cx: &mut Context<Self>) {
        let name = i.title(); let id = self.add(name, From::Made, Opened { items: vec![i], format: "New", ..Default::default() }, cx);
        if let Some(s) = self.sources.iter_mut().find(|s| s.id == id) { s.unsaved = unsaved; }
        self.hide_form(w, cx); self.show = None; self.text.clear(); self.search.update(cx, |s, cx| s.set_value("", w, cx)); self.go_tab(Tab::One(id), cx); self.pick(0, false, cx);
    }
    fn copy(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let s: String = self.picked.iter().filter_map(|a| self.item(*a)).filter_map(|i| match &i.what { What::Cert(c) => Some(pem("CERTIFICATE", &c.der)), What::Req(r) => Some(pem("CERTIFICATE REQUEST", &r.der)), What::Key => None }).collect();
        if s.is_empty() { return; } cx.write_to_clipboard(ClipboardItem::new_string(s)); w.push_notification(Notification::success("Copied as PEM text."), cx);
    }

    // Drawing
    fn tabs(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let tab = |on: bool, id: SharedString, label: SharedString| h_flex().id(id).role(Role::Tab).aria_label(label.clone()).aria_selected(on).test_support().h(px(34.)).px(px(12.)).gap(px(8.)).flex_shrink_0().rounded(px(10.)).border_1().cursor_pointer().text_size(px(13.))
            .map(|d| if on { d.bg(linear_gradient(180., linear_color_stop(sheen(0.16), 0.), linear_color_stop(sheen(0.05), 1.))).border_color(sheen(0.18)).text_color(hue(TEXT, 1.)) } else { d.border_color(hue(0, 0.)).text_color(hue(MUTED, 1.)).hover(|s| s.bg(sheen(0.06)).text_color(hue(TEXT, 1.))) });
        let text = |s: SharedString| div().max_w(px(220.)).truncate().child(s);
        h_flex().w_full().h(px(36.)).child(div().id("tabs").flex().flex_1().min_w_0().gap(px(6.)).overflow_x_scroll().track_scroll(&self.bar)
            .when(self.sources.len() > 1, |d| d.child(tab(self.tab == Tab::All, "tab-all".into(), "Everything".into()).child("Everything").child(div().text_color(hue(FAINT, 1.)).child(self.everything().filter(|(_, i)| !self.spoken_for(i)).count().to_string())).on_click(cx.listener(|a, _, _, cx| a.go_tab(Tab::All, cx)))))
            .children(self.sources.iter().map(|s| { let id = s.id; let name: SharedString = s.name.clone().into(); tab(self.tab == Tab::One(id), format!("tab-{id}").into(), name.clone())
                .when(s.locked, |d| d.child(Icon::new(IconName::Lock).size(px(13.)).text_color(hue(EMBER, 1.)))).when(s.unsaved, |d| d.child(div().size(px(7.)).rounded_full().bg(hue(EMBER, 1.)).shadow(glow(EMBER, 0.8)))).child(text(name))
                .when(s.unsaved, |d| d.child(div().text_color(hue(EMBER, 1.)).child("Not saved"))).when(!s.unsaved && s.items.len() > 1, |d| d.child(div().text_color(hue(FAINT, 1.)).child(s.items.len().to_string())))
                .on_click(cx.listener(move |a, _, _, cx| a.go_tab(Tab::One(id), cx)))
                .child(div().id(("close", id as usize)).role(Role::Button).aria_label(format!("Close {}", s.name)).test_support().ml(px(-2.)).size(px(18.)).flex().items_center().justify_center().rounded(px(5.)).hover(|s| s.bg(sheen(0.14))).child(Icon::new(IconName::X).size(px(12.)).text_color(hue(MUTED, 1.))).on_click(cx.listener(move |a, _, w, cx| { cx.stop_propagation(); a.close(id, w, cx) }))) })))
    }
    fn strip(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = now(); let end = 728 * DAY; let mut slots = [0u32; SLOTS]; let mut seen: Vec<&str> = vec![]; let (mut soon, mut gone) = (0, 0);
        let picked = self.picked.first().and_then(|a| self.item(*a)).and_then(|i| i.cert()).map(|c| c.to);
        for s in self.sources.iter().filter(|s| self.tab == Tab::All || self.tab == Tab::One(s.id)) { for c in s.items.iter().filter_map(|i| i.cert()) { if seen.contains(&&*c.sha256) { continue; } seen.push(&c.sha256); let d = c.to - n; if d < 0 { gone += 1; } else { if d < 30 * DAY { soon += 1; } if d < end { slots[(d * SLOTS as i64 / end) as usize] += 1; } } } }
        let mark = picked.filter(|t| *t >= n && *t < n + end).map(|t| (t - n) as f32 / end as f32); let keep = self.chart.clone();
        let line = |t: String, c: u32| div().text_color(hue(c, 1.)).child(t);
        let when = |k: i64| { let (y, m, ..) = civil(n + end * k / 4); let m = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"][m as usize - 1]; format!("{m} {y}") };
        glass().w_full().h(px(92.)).flex_shrink_0().px(px(14.)).pt(px(8.)).pb(px(6.)).flex().flex_col().gap(px(4.))
            .child(h_flex().w_full().gap(px(14.)).text_size(px(12.5)).child(div().font_weight(FontWeight::SEMIBOLD).child("Expiring in the next two years")).child(div().flex_1()).when(soon > 0, |d| d.child(line(format!("{soon} within 30 days"), EMBER))).when(gone > 0, |d| d.child(line(format!("{gone} already expired"), GONE))).when(soon == 0 && gone == 0, |d| d.child(line("Nothing expires within 30 days".into(), MUTED))))
            .child(div().id("strip").role(Role::Button).aria_label("Expiry calendar").test_support().flex_1().min_h_0().cursor_pointer().child(canvas(move |b, _, _| keep.set(b), move |b, _, w, _| {
                let top = slots.iter().copied().max().unwrap_or(0).max(1) as f32; let (wd, ht) = (f32::from(b.size.width) / SLOTS as f32, f32::from(b.size.height));
                w.paint_quad(fill(Bounds::new(point(b.origin.x, b.origin.y + px(ht - 1.)), size(b.size.width, px(1.))), sheen(0.10)));
                for (i, v) in slots.iter().enumerate().filter(|x| *x.1 > 0) { let h = ((*v as f32 / top).sqrt() * ht).max(5.); let c = if (i as i64 * end / SLOTS as i64) < 30 * DAY { EMBER } else { VOLT }; w.paint_quad(fill(Bounds::new(point(b.origin.x + px(i as f32 * wd), b.origin.y + px(ht - h)), size(px((wd - 2.).max(2.)), px(h))), hue(c, if c == EMBER { 1. } else { 0.75 })).corner_radii(px(1.5))); }
                if let Some(m) = mark { let x = b.origin.x + px(m * f32::from(b.size.width)); w.paint_quad(fill(Bounds::new(point(x - px(3.), b.origin.y - px(2.)), size(px(8.), px(ht + 2.))), hue(TEXT, 0.10))); w.paint_quad(fill(Bounds::new(point(x, b.origin.y - px(2.)), size(px(2.), px(ht + 2.))), hue(TEXT, 0.95))); }
            }).size_full()).on_click(cx.listener(move |a, e: &ClickEvent, _, cx| { let b = a.chart.get(); let t = now() + (f32::from(e.position().x - b.origin.x) as f64 / f32::from(b.size.width).max(1.) as f64 * end as f64) as i64; let near = a.rows.iter().enumerate().filter_map(|(i, r)| a.item(r.0)?.cert().filter(|c| c.to >= now()).map(|c| (i, (c.to - t).abs()))).min_by_key(|x| x.1); if let Some((i, _)) = near { a.pick(i, false, cx); } })))
            .child(h_flex().w_full().justify_between().text_size(px(11.)).line_height(px(13.)).font_family(MONO).text_color(hue(FAINT, 1.)).child("Today").children((1..5).map(when)))
    }
    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let f = |s: Show| cx.listener(move |a: &mut Self, _: &ClickEvent, _, cx| { a.show = if a.show == Some(s) { None } else { Some(s) }; a.arrange(cx); });
        let total = self.sources.iter().filter(|s| self.tab == Tab::All || self.tab == Tab::One(s.id)).flat_map(|s| &s.items).filter(|i| self.tab != Tab::All || !self.spoken_for(i)).count();
        h_flex().w_full().h(px(32.)).gap(px(8.)).pl(px(1.))
            .child(chip("soon", "Next 90 days", self.show == Some(Show::Soon), EMBER, "Only what expires in the next 90 days", f(Show::Soon))).child(chip("expired", "Expired", self.show == Some(Show::Expired), GONE, "Only what has expired", f(Show::Expired)))
            .child(chip("keys", "With a key", self.show == Some(Show::Keys), VOLT, "Only what has its private key", f(Show::Keys))).child(chip("signers", "Signers", self.show == Some(Show::Signers), VOLT, "Only certificates that can sign others", f(Show::Signers)))
            .child(div().w(px(1.)).h(px(16.)).bg(sheen(0.14))).child(chip("tree", "Who signed what", self.tree, VOLT, "Show each certificate under the one that signed it", cx.listener(|a, _, _, cx| { a.tree = !a.tree; a.top = 0.; a.arrange(cx); if let Some(p) = a.picked.first().copied() && let Some(i) = a.rows.iter().position(|r| r.0 == p) { a.reveal(i); } })))
            .child(div().flex_1()).child(div().text_size(px(12.5)).text_color(hue(MUTED, 1.)).child(if self.rows.len() == total { plural(total as i64, "item") } else { format!("{} of {total}", self.rows.len()) }))
    }
    fn list(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let n = self.rows.len(); let first = self.top.floor() as usize; let count = self.height().ceil() as usize + 1; let shift = (self.top - self.top.floor()) as f32 * ROW; let keep = self.area.clone(); let me = cx.weak_entity();
        let bar = (n as f64 > self.height()).then(|| { let h = f32::from(self.area.get().size.height); let thumb = (h * (self.height() / n as f64) as f32).max(36.); (((h - thumb) as f64 * (self.top / self.lowest().max(1.))) as f32, thumb) });
        let locked = match self.tab { Tab::One(id) => self.source(id).filter(|s| s.locked && s.items.is_empty()).map(|s| s.id), _ => None };
        glass().flex_1().min_h_0().w_full().relative().overflow_hidden().id("list").role(Role::List).aria_label("Certificates")
            .child(canvas(move |b, w, cx| { if keep.replace(b).size != b.size { let me = me.clone(); w.defer(cx, move |_, cx| { me.update(cx, |a, cx| { a.top = a.top.clamp(0., a.lowest()); cx.notify(); }).ok(); }); } }, |_, _, _, _| {}).absolute().inset_0().my(px(6.)))
            .child(div().absolute().left_0().right(px(12.)).top(px(6. - shift)).flex().flex_col().children((first..(first + count).min(n)).filter_map(|i| {
                let (a, deep) = self.rows[i]; let x = self.item(a)?; let on = self.picked.contains(&a); let cert = x.cert(); let c = cert.map_or(VOLT, |c| urgency(c));
                let last = self.rows.get(i + 1).is_none_or(|r| r.1 < deep); let has = x.held || self.key_of(x).is_some();
                let (kind, by) = match &x.what { What::Cert(c) => (c.key.to_string(), if c.is_root() { if c.x.ca { "Itself, a root".to_string() } else { "Itself".into() } } else { title(&c.issuer, &Default::default()) }), What::Req(r) => (r.key.to_string(), "Not signed yet".into()), What::Key => (x.key.as_ref().map(|k| k.kind.to_string()).unwrap_or_default(), String::new()) };
                let dim = cert.is_some_and(|c| c.to < now() - 90 * DAY);
                Some(h_flex().id(("row", i)).role(Role::ListItem).aria_label(SharedString::from(x.title())).test_support().w_full().h(px(ROW)).flex_shrink_0().pl(px(12.)).gap(px(12.)).text_size(px(13.))
                    .map(|d| if on { d.bg(linear_gradient(90., linear_color_stop(hue(VOLT, 0.36), 0.), linear_color_stop(hue(VOLT, 0.12), 1.))) } else if (c == GONE || c == EMBER) && !dim { d.bg(hue(c, 0.075)).hover(|s| s.bg(hue(c, 0.14))) } else { d.hover(|s| s.bg(sheen(0.045))) })
                    .child(div().w(px(150.)).flex_shrink_0().text_size(px(12.5)).text_color(hue(if dim { FAINT } else { c }, 1.)).child(match &x.what { What::Cert(c) => left(c), What::Req(_) => "Request".into(), What::Key => "Private key".into() }))
                    .child(div().w(px(84.)).flex_shrink_0().font_family(MONO).text_size(px(12.)).text_color(hue(FAINT, 1.)).child(cert.map(|c| date(c.to)).unwrap_or_default()))
                    .child(h_flex().flex_1().min_w_0().h_full().gap(px(8.)).when(self.tree && deep > 0, |d| d.pl(px((deep - 1) as f32 * 20.)).child(twig(if c == MUTED || c == TEXT { VOLT } else { c }, if last { Twig::Last } else { Twig::Middle }, ROW))).child(div().min_w_0().truncate().text_color(hue(if dim { MUTED } else { TEXT }, 1.)).child(x.title()))
                        .when(has, |d| d.child(Icon::new(IconName::KeyRound).size(px(14.)).flex_shrink_0().text_color(hue(VOLT, 1.)))).when(cert.is_some_and(|c| c.x.ca && !c.is_root()), |d| d.child(tag("Signer", VOLT))))
                    .child(div().w(px(210.)).flex_shrink_0().truncate().text_color(hue(MUTED, 1.)).child(by)).child(div().w(px(84.)).flex_shrink_0().text_size(px(12.)).text_color(hue(MUTED, 1.)).truncate().child(kind))
                    .when(self.tab == Tab::All, |d| d.child(div().w(px(150.)).flex_shrink_0().truncate().text_size(px(12.)).text_color(hue(FAINT, 1.)).child(self.source(a.0).map(|s| s.name.clone()).unwrap_or_default())))
                    .on_click(cx.listener(move |a, e: &ClickEvent, w, cx| { a.focus.focus(w, cx); a.pick(i, e.modifiers().control, cx); if e.click_count() == 2 { a.start_save(w, cx); } })))
            })))
            .when(n == 0, |d| d.child(v_flex().absolute().inset_0().items_center().justify_center().gap(px(12.)).text_color(hue(MUTED, 1.)).map(|d| match locked { Some(id) => d.child(Icon::new(IconName::Lock).size(px(26.)).text_color(hue(EMBER, 1.))).child("This file needs its password.").child(Button::new("unlock").primary().label("Unlock").on_click(cx.listener(move |a, _, w, cx| a.show_form(Form::Unlock(id), w, cx)))), None => d.child(if self.show.is_some() || !self.text.is_empty() { "Nothing matches." } else { "Nothing here." }) })))
            .when_some(bar, |d, (y, h)| d.child(div().id("scrollbar").absolute().right(px(2.)).top(px(6.)).bottom(px(6.)).w(px(10.)).on_mouse_down(MouseButton::Left, cx.listener(|a, e: &MouseDownEvent, _, cx| { a.drag = true; a.drag_to(e.position, cx); })).child(div().absolute().right(px(2.)).top(px(y)).w(px(5.)).h(px(h)).rounded_full().bg(sheen(if self.drag { 0.5 } else { 0.26 })))))
            .on_scroll_wheel(cx.listener(|a, e: &ScrollWheelEvent, _, cx| { let d = e.delta.pixel_delta(px(ROW)); a.top = (a.top - f32::from(d.y) as f64 / ROW as f64).clamp(0., a.lowest()); cx.notify(); }))
    }
    fn drag_to(&mut self, p: Point<Pixels>, cx: &mut Context<Self>) { let b = self.area.get(); self.top = (f32::from(p.y - b.origin.y) / f32::from(b.size.height).max(1.)).clamp(0., 1.) as f64 * self.lowest(); cx.notify(); }
    fn notes(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let Tab::One(id) = self.tab else { let n = self.sources.iter().filter(|s| s.locked).count(); return (n > 0).then(|| h_flex().w_full().gap(px(8.)).pl(px(4.)).text_size(px(12.5)).text_color(hue(EMBER, 1.)).child(Icon::new(IconName::Lock).size(px(13.))).child(format!("{} locked. Pick its tab to give the password.", if n == 1 { "1 file is".to_string() } else { format!("{n} files are") })).into_any_element()) };
        let s = self.source(id)?; if s.notes.is_empty() && !(s.locked && !s.items.is_empty()) { return None; }
        Some(v_flex().w_full().gap(px(4.)).pl(px(4.)).text_size(px(12.5)).text_color(hue(MUTED, 1.)).when(s.locked, |d| d.child(h_flex().gap(px(8.)).text_color(hue(EMBER, 1.)).child(Icon::new(IconName::Lock).size(px(13.))).child("The private keys here are locked.").child(Button::new("unlock-keys").small().secondary().label("Unlock").on_click(cx.listener(move |a, _, w, cx| a.show_form(Form::Unlock(id), w, cx)))))).children(s.notes.iter().take(3).map(|n| div().child(n.clone()))).when(s.notes.len() > 3, |d| d.child(format!("And {} more.", s.notes.len() - 3))).into_any_element())
    }
    fn detail(&self, tall: f32, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.picked.is_empty() { return None; }
        let frame = glass().w_full().h(px(tall)).flex_shrink_0().overflow_hidden().flex();
        let save = Button::new("save").small().primary().icon(IconName::Save).label("Save as").on_click(cx.listener(|a, _, w, cx| a.start_save(w, cx)));
        let head = |t: String| h_flex().w_full().h(px(46.)).flex_shrink_0().pl(px(16.)).pr(px(10.)).gap(px(6.)).child(div().flex_1().min_w_0().truncate().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(t));
        if self.picked.len() > 1 { let keys = self.picked.iter().filter(|a| self.item(**a).is_some_and(|i| self.key_of(i).is_some())).count(); return Some(frame.child(v_flex().size_full().child(head(format!("{} picked", self.picked.len())).child(Button::new("copy").small().ghost().icon(IconName::Copy).label("Copy as text").on_click(cx.listener(|a, _, w, cx| a.copy(w, cx)))).child(save)).child(div().px(px(16.)).text_color(hue(MUTED, 1.)).child(format!("Save as puts them in one file together. {} their private key.", match keys { 0 => "None of them have".to_string(), 1 => "1 of them has".into(), n => format!("{n} of them have") })))).into_any_element()); }
        let a = self.picked[0]; let i = self.item(a)?; let has = self.key_of(i);
        let mono = |s: String| div().font_family(MONO).text_size(px(12.)).child(s);
        let say = |icon: IconName, c: u32, t: String| h_flex().items_start().gap(px(9.)).text_size(px(13.)).child(Icon::new(icon).size(px(15.)).mt(px(3.)).flex_shrink_0().text_color(hue(c, 1.))).child(div().flex_1().min_w_0().child(t));
        let mut body = v_flex().px(px(16.)).pb(px(14.)).gap(px(7.)); let mut facts = v_flex().gap(px(6.)); let mut buttons: Vec<AnyElement> = vec![];
        let key_line = |b: Div| if i.held { b.child(say(IconName::KeyRound, VOLT, "Windows holds its private key.".into())) } else if let Some(k) = &has { let far = i.key.is_none().then(|| self.everything().find(|(_, x)| x.key.as_ref().is_some_and(|y| Arc::ptr_eq(y, k))).and_then(|(p, _)| self.source(p.0)).map(|s| s.name.clone())).flatten(); b.child(say(IconName::KeyRound, VOLT, match far { Some(n) => format!("Its private key is in {n}. Save as can put them together."), None => "Its private key is here.".into() })) } else { b };
        match &i.what {
            What::Cert(c) => {
                let u = urgency(c); body = body.child(say(IconName::Clock, if u == MUTED || u == TEXT { NEW } else { u }, format!("{}. It runs from {} to {}.", left(c), date(c.from), date(c.to))));
                let v = self.verdict.as_ref().filter(|v| v.0 == c.sha256);
                match v { None => body = body.child(say(IconName::ShieldCheck, FAINT, "Asking Windows about it".into())), Some((_, Err(m), _)) => body = body.child(say(IconName::ShieldAlert, EMBER, m.clone())), Some((_, Ok(v), online)) => {
                    if v.trusted { body = body.child(say(IconName::ShieldCheck, NEW, "This PC trusts it.".into())); } else { for p in v.problems.iter().filter(|p| !(matches!(v.revoked, Revoked::Yes(_)) && p.contains("revoked"))) { body = body.child(say(IconName::ShieldAlert, EMBER, p.to_string())); } }
                    if *online { body = body.child(match &v.revoked { Revoked::No => say(IconName::ShieldCheck, NEW, "It hasn't been revoked. Checked just now.".into()), Revoked::Yes(t) => say(IconName::ShieldAlert, GONE, match t { Some(t) => format!("It was revoked on {}.", date(*t)), None => "It has been revoked.".into() }), Revoked::Unknown(m) => say(IconName::Globe, EMBER, format!("Can't tell if it's been revoked. {m}")), Revoked::NotAsked => say(IconName::Globe, FAINT, String::new()) }); }
                } }
                body = key_line(body);
                if c.key.weak() { body = body.child(say(IconName::TriangleAlert, EMBER, format!("{} is too weak by today's rules.", c.key))); }
                if c.old_hash() && !c.is_root() { body = body.child(say(IconName::TriangleAlert, EMBER, format!("It's signed with {}, which most software now rejects.", c.signed_with.rsplit(' ').next().unwrap_or("")))); }
                if !c.x.unknown_critical.is_empty() { body = body.child(say(IconName::TriangleAlert, EMBER, format!("It carries a rule RuneVault doesn't know: {}", c.x.unknown_critical.join(", ")))); }
                // Above it, root first, ending with itself.
                let up = match v { Some((_, Ok(v), _)) if v.chain.len() > 1 => v.chain.iter().skip(1).filter_map(|d| Cert::read(d).map(Arc::new)).collect(), _ => chain(c, &self.pool()) };
                if !up.is_empty() { let mut names: Vec<(String, u32)> = up.iter().rev().map(|c| (c.title(), urgency(c))).collect(); names.push((c.title(), u)); let n = names.len();
                    body = body.child(v_flex().mt(px(4.)).children(names.into_iter().enumerate().map(|(k, (t, c))| h_flex().h(px(24.)).pl(px(k.saturating_sub(1) as f32 * 20.)).gap(px(8.)).when(k > 0, |d| d.child(twig(if c == MUTED || c == TEXT { VOLT } else { c }, Twig::Last, 24.))).child(div().text_size(px(13.)).text_color(hue(if k + 1 == n { TEXT } else { MUTED }, 1.)).truncate().child(t))))); }
                facts = facts.child(fact("Name", div().child(full(&c.subject)))).when(!c.x.sans.is_empty(), |d| d.child(fact("Good for", div().child(if c.x.sans.len() > 40 { format!("{}, and {} more", c.x.sans[..40].join(", "), c.x.sans.len() - 40) } else { c.x.sans.join(", ") })))).child(fact("Signed by", div().child(full(&c.issuer)))).when(!i.alias.is_empty(), |d| d.child(fact("Alias", div().child(i.alias.clone()))))
                    .when(!c.x.uses.is_empty(), |d| d.child(fact("Used for", div().child(c.x.uses.join(", "))))).when(!c.x.usage.is_empty(), |d| d.child(fact("Key use", div().child(c.x.usage.join(", "))))).child(fact("Can sign", div().child(if !c.x.ca { "No".to_string() } else { match c.x.path { Some(0) => "Yes, but not other signers".into(), Some(n) => format!("Yes, up to {n} deep"), None => "Yes".into() } })))
                    .child(fact("Key", div().child(c.key.to_string()))).child(fact("Signature", div().child(c.signed_with.clone()))).child(fact("From", mono(moment(c.from)))).child(fact("To", mono(moment(c.to)))).child(fact("Serial", mono(c.serial.clone()))).child(fact("SHA-256", mono(spaced(&c.sha256)))).child(fact("SHA-1", mono(spaced(&c.sha1))))
                    .when(!c.x.ocsp.is_empty(), |d| d.child(fact("OCSP", mono(c.x.ocsp.join("\n"))))).when(!c.x.crl.is_empty(), |d| d.child(fact("Revocations", mono(c.x.crl.join("\n"))))).when(!c.x.others.is_empty(), |d| d.child(fact("Also has", div().child(c.x.others.join(", ")))));
                buttons.push(Button::new("online").small().secondary().icon(IconName::Globe).label(if self.checking { "Checking" } else { "Check online" }).disabled(self.checking).tooltip("Ask its issuer whether it's been revoked. This goes online").on_click(cx.listener(|a, _, _, cx| { a.look(true, cx); cx.notify(); })).into_any_element());
            }
            What::Req(r) => {
                body = body.child(match r.proven { Some(true) => say(IconName::ShieldCheck, NEW, "It's signed by the key it asks for, so it hasn't been altered.".into()), Some(false) => say(IconName::ShieldAlert, GONE, "Its signature doesn't check out. It may have been altered.".into()), None => say(IconName::ShieldAlert, EMBER, format!("RuneVault can't check {}.", r.signed_with)) });
                body = key_line(body); if r.key.weak() { body = body.child(say(IconName::TriangleAlert, EMBER, format!("{} is too weak by today's rules.", r.key))); } if r.x.ca { body = body.child(say(IconName::TriangleAlert, EMBER, "It asks to be able to sign others. RuneVault won't grant that.".into())); }
                body = body.child(div().text_size(px(13.)).text_color(hue(MUTED, 1.)).child("Send it to your CA, or sign it with one open here. When the certificate comes back, open it and it joins up with this key."));
                facts = facts.child(fact("Name", div().child(full(&r.subject)))).when(!r.x.sans.is_empty(), |d| d.child(fact("Asks for", div().child(r.x.sans.join(", "))))).child(fact("Key", div().child(r.key.to_string()))).child(fact("Signature", div().child(r.signed_with.clone())));
                let by = self.signers().first().copied(); buttons.push(Button::new("sign").small().secondary().icon(IconName::Link).label("Sign it").disabled(by.is_none()).tooltip(if by.is_none() { "Open or create a CA with its key first" } else { "Turn this request into a certificate" }).on_click(cx.listener(move |x, _, w, cx| x.show_form(Form::Sign { req: a, by, days: 365 }, w, cx))).into_any_element());
            }
            What::Key => { let k = i.key.as_ref()?; body = body.child(say(IconName::KeyRound, VOLT, "A private key on its own. Open its certificate and the two join up.".into())); if k.kind.weak() { body = body.child(say(IconName::TriangleAlert, EMBER, format!("{} is too weak by today's rules.", k.kind))); } facts = facts.child(fact("Key", div().child(k.kind.to_string()))).when(!i.alias.is_empty(), |d| d.child(fact("Alias", div().child(i.alias.clone())))); }
        }
        let text = !matches!(i.what, What::Key);
        Some(frame.child(v_flex().flex_1().min_w_0().h_full().child(head(i.title()).children(buttons).when(text, |d| d.child(Button::new("copy").small().ghost().icon(IconName::Copy).label("Copy as text").on_click(cx.listener(|a, _, w, cx| a.copy(w, cx))))).child(save)).child(div().flex_1().min_h_0().child(div().id("text").size_full().overflow_y_scrollbar().child(body))))
            .child(div().w(px(430.)).h_full().flex_shrink_0().border_l_1().border_color(sheen(0.08)).child(div().id("facts").size_full().overflow_y_scrollbar().child(div().p(px(16.)).child(facts)))).into_any_element())
    }
    fn form(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (f, x) = (self.form.clone()?, self.fields.as_ref()?);
        let label = |t: &'static str| div().w(px(104.)).flex_shrink_0().pt(px(6.)).text_size(px(13.)).text_color(hue(MUTED, 1.)).child(t);
        let line = |t: &'static str, e: AnyElement| h_flex().items_start().w_full().gap(px(12.)).child(label(t)).child(div().flex_1().min_w_0().child(e));
        let input = |t: &'static str, e: &Entity<InputState>| line(t, Input::new(e).aria_label(t).bg(sheen(0.055)).into_any_element());
        let chips = |v: Vec<AnyElement>| h_flex().flex_wrap().gap(px(7.)).children(v).into_any_element();
        let note = |t: String| div().text_size(px(12.5)).text_color(hue(MUTED, 1.)).child(t);
        let set = |g: Form| cx.listener(move |a: &mut Self, _: &ClickEvent, _, cx| { a.form = Some(g.clone()); a.wrong = None; cx.notify(); });
        let days = |now: i64, with: &dyn Fn(i64) -> Form| chips([(90, "90 days"), (365, "1 year"), (730, "2 years"), (1825, "5 years"), (3650, "10 years")].into_iter().map(|(d, t)| chip(SharedString::from(format!("days-{d}")), t, d == now, VOLT, "How long it lasts", set(with(d))).into_any_element()).collect());
        let signers = |by: Option<At>, own: bool, with: &dyn Fn(Option<At>) -> Form| { let mut v = vec![]; if own { v.push(chip("by-self", "Itself", by.is_none(), VOLT, "Self-signed. Devices won't trust it until you add it to them", set(with(None))).into_any_element()); } for (n, s) in self.signers().into_iter().take(8).enumerate() { v.push(chip(SharedString::from(format!("by-{n}")), self.item(s).map(|i| i.title()).unwrap_or_default(), by == Some(s), VOLT, "Signs with this CA's key", set(with(Some(s)))).into_any_element()); } chips(v) };
        let (title, go, body): (String, &str, Div) = match f.clone() {
            Form::Unlock(id) => (format!("Unlock {}", self.source(id)?.name), "Unlock", v_flex().gap(px(12.)).child(input("Password", &x.pass))),
            Form::Create { kind, key, by, days: d } => {
                let mk = move |kind, key, by, days| Form::Create { kind, key, by, days };
                let kinds = [(Kind::Own, "Certificate", "For a server, device or person"), (Kind::Request, "Signing request", "To send to a CA, such as DigiCert or your company's"), (Kind::Ca, "Certificate authority", "Signs your other certificates")];
                ("Create".into(), match kind { Kind::Request => "Create request", Kind::Ca => "Create CA", _ => "Create certificate" }, v_flex().gap(px(12.))
                    .child(line("What", chips(kinds.into_iter().map(|(k, t, tip)| chip(SharedString::from(format!("kind-{t}")), t, k == kind, VOLT, tip, set(mk(k, if k == Kind::Ca && key == Make::P256 { Make::P384 } else { key }, if k == Kind::Ca { None } else { by }, if k == Kind::Ca { 3650 } else if kind == Kind::Ca { 365 } else { d }))).into_any_element()).collect())))
                    .child(input("Name", &x.name)).when(kind != Kind::Ca, |b| b.child(input("Also good for", &x.sans)))
                    .child(h_flex().gap(px(12.)).child(div().flex_1().child(input("Organisation", &x.org))).child(h_flex().w(px(150.)).items_start().gap(px(10.)).child(div().pt(px(6.)).text_size(px(13.)).text_color(hue(MUTED, 1.)).child("Country")).child(Input::new(&x.country).aria_label("Country").bg(sheen(0.055)))))
                    .child(line("Key", chips(MAKE.iter().map(|(m, t)| chip(SharedString::from(format!("key-{t}")), *t, *m == key, VOLT, match m { Make::Rsa2048 => "Works with everything, old gear included", Make::Rsa3072 | Make::Rsa4096 => "Works with everything. Slower", Make::P256 => "Fast, and works with anything from the last ten years", Make::Ed25519 => "Modern, but browsers and Windows don't accept it for websites", _ => "Stronger, and a little slower" }, set(mk(kind, *m, by, d))).into_any_element()).collect())))
                    .when(kind != Kind::Request, |b| b.child(line("Signed by", signers(by, true, &|s| mk(kind, key, s, d)))).child(line("Lasts", days(d, &|n| mk(kind, key, by, n))))
                        .when(kind == Kind::Own && by.is_none(), |b| b.child(note("Signed by itself, so devices will warn about it until you add it to them. Create a certificate authority first and they only need to trust that once.".into())))
                        .when(kind == Kind::Own && d > 398, |b| b.child(note("Apple devices and Chrome refuse website certificates that last this long from public CAs. Your own CA is usually fine up to 825 days.".into())))))
            }
            Form::Sign { req, by, days: d } => (format!("Sign {}", self.item(req)?.title()), "Sign", v_flex().gap(px(12.)).child(line("Signed by", signers(by, false, &|s| Form::Sign { req, by: s, days: d }))).child(line("Lasts", days(d, &|n| Form::Sign { req, by, days: n }))).child(note("The certificate gets the name and addresses the request asks for, and nothing else.".into()))),
            Form::Save { what, how, chain: up, bare } => {
                let mk = |how, chain, bare| Form::Save { what: what.clone(), how, chain, bare }; let pool = self.pool();
                let above = what.iter().filter_map(|a| self.item(*a)?.cert()).map(|c| chain(c, &pool).len()).max().unwrap_or(0);
                let free = how.has_key() && !how.needs_password(); let pass = how.has_key() && !(free && bare);
                (if what.len() > 1 { format!("Save {} together", what.len()) } else { format!("Save {}", self.item(what[0])?.title()) }, "Choose where", v_flex().gap(px(12.))
                    .child(line("Format", chips(self.formats(&what).into_iter().map(|h| chip(SharedString::from(format!("how-{h:?}")), h.name(), h == how, VOLT, h.about(), set(mk(h, up, bare))).into_any_element()).collect()))).child(line("", note(format!("{}.", how.about())).into_any_element()))
                    .when(above > 0 && !matches!(how, Save::Der | Save::Key), |b| b.child(line("Chain", chips(vec![chip("chain", if above == 1 { "Include the certificate above it".to_string() } else { format!("Include the {above} certificates above it") }, up, VOLT, "Servers usually need these to be trusted", set(mk(how, !up, bare))).into_any_element()]))))
                    .when(free, |b| b.child(line("Protection", chips(vec![chip("bare", "No password", bare, EMBER, "Anyone who gets the file gets the key", set(mk(how, up, !bare))).into_any_element()])))).when(free && bare, |b| b.child(line("", note("Anyone who gets this file gets the private key. Servers such as nginx need it this way, so keep it somewhere only they can read.".into()).into_any_element())))
                    .when(pass, |b| b.child(input("Password", &x.pass)).child(input("Again", &x.again))))
            }
        };
        let busy = self.busy;
        Some(div().id("shade").absolute().inset_0().bg(hue(0x05070c, 0.62)).occlude().flex().items_center().justify_center()
            .child(v_flex().id("form").role(Role::Dialog).aria_label(SharedString::from(title.clone())).w(px(660.)).max_h(relative(0.92)).p(px(22.)).gap(px(16.)).rounded(px(16.)).bg(rgb(0x141a26)).border_1().border_color(sheen(0.16)).shadow(glow(VOLT, 0.25))
                .child(div().text_size(px(17.)).font_weight(FontWeight::SEMIBOLD).truncate().child(title)).child(body)
                .child(h_flex().w_full().gap(px(8.)).child(div().flex_1().min_w_0().text_size(px(13.)).map(|d| match (&self.wrong, busy) { (Some(m), _) => d.text_color(hue(EMBER, 1.)).child(m.clone()), (_, Some(b)) => d.text_color(hue(MUTED, 1.)).child(b), _ => d })).child(Button::new("cancel").ghost().label("Cancel").on_click(cx.listener(|a, _, w, cx| a.hide_form(w, cx)))).child(Button::new("go").primary().label(go.to_string()).disabled(busy.is_some()).on_click(cx.listener(|a, _, w, cx| a.go(w, cx)))))))
    }
    fn welcome(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let soon = |v: &Vec<Item>| v.iter().filter_map(|i| i.cert()).filter(|c| { let d = c.to - now(); (0..30 * DAY).contains(&d) }).count();
        v_flex().flex_1().min_h_0().w_full().items_center().justify_center().gap(px(22.)).child(mark(Rune::Algiz, 64.)).child(div().text_size(px(24.)).font_weight(FontWeight::SEMIBOLD).child("Drop certificates and keystores here"))
            .child(div().mt(px(-14.)).text_color(hue(MUTED, 1.)).child("Open as many as you like and see what expires next. Nothing leaves this PC unless you ask."))
            .child(h_flex().gap(px(10.)).child(Button::new("w-files").primary().icon(IconName::FilePlus).label("Open files").on_click(cx.listener(|a, _, w, cx| a.ask_files(false, w, cx)))).child(Button::new("w-folder").secondary().icon(IconName::FolderPlus).label("Open a folder").on_click(cx.listener(|a, _, w, cx| a.ask_files(true, w, cx)))).child(Button::new("w-create").secondary().icon(IconName::Plus).label("Create").on_click(cx.listener(|a, _, w, cx| a.start_create(w, cx)))))
            .child(glass().mt(px(10.)).w(px(600.)).p(px(16.)).child(div().mb(px(8.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child("Already on this PC")).child(v_flex().children(STORES.iter().enumerate().map(|(i, s)| { let v = self.known[i].as_ref(); let hot = v.map_or(0, soon);
                h_flex().id(("known", i)).role(Role::Button).aria_label(s.2).test_support().w_full().h(px(32.)).rounded(px(6.)).cursor_pointer().hover(|s| s.bg(sheen(0.07))).child(twig(if hot > 0 { EMBER } else { VOLT }, if i + 1 == STORES.len() { Twig::Last } else { Twig::Middle }, 32.)).child(div().w(px(150.)).flex_shrink_0().child(s.2)).child(div().flex_1().min_w_0().truncate().text_size(px(12.5)).text_color(hue(MUTED, 1.)).child(s.3)).when(hot > 0, |d| d.child(div().text_size(px(12.)).text_color(hue(EMBER, 1.)).child(format!("{hot} within 30 days")))).child(div().w(px(48.)).pr(px(8.)).text_right().font_family(MONO).text_size(px(12.)).text_color(hue(FAINT, 1.)).child(v.map_or("…".into(), |v| v.len().to_string()))).on_click(cx.listener(move |a, _, _, cx| a.open_windows(&[i], cx))) }))))
    }
    fn status(&self) -> impl IntoElement {
        let one = match self.tab { Tab::One(id) => self.source(id), _ => None };
        h_flex().w_full().h(px(30.)).px(px(6.)).gap(px(8.)).text_size(px(12.)).text_color(hue(MUTED, 1.)).child(div().size(px(7.)).ml(px(6.)).rounded_full().bg(hue(NEW, 1.)).shadow(glow(NEW, 0.7)))
            .child(match (self.sources.len(), one) { (0, _) => "Nothing open".to_string(), (_, Some(s)) => match &s.from { From::File(p) => format!("{}, {}", s.format, p.display()), From::Windows(i) => format!("Windows store, read only: {}", { let s = STORES[*i].3; format!("{}{}", s[..1].to_lowercase(), &s[1..]) }), From::Made => if s.unsaved { "Made here. Save it to keep it".into() } else { "Made here".into() } }, (n, _) => format!("{} open", plural(n as i64, "place")) })
            .child(div().flex_1()).child(concat!("RuneVault ", env!("CARGO_PKG_VERSION"))).child(div().w(px(6.)))
    }
}
fn sheet(d: gpui_kit::component::dialog::AlertDialog) -> gpui_kit::component::dialog::AlertDialog { d.bg(rgb(0x141a26)).border_1().border_color(sheen(0.16)).rounded(px(14.)).margin_top(px(210.)) }

impl Focusable for RuneVault { fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() } }
impl Render for RuneVault {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let any = !self.sources.is_empty(); let page = (self.height().floor() - 1.).max(1.) as isize;
        let rail = v_flex().w(px(84.)).h_full().flex_shrink_0().items_center().gap(px(6.)).pt(px(8.)).pb(px(8.))
            .child(rail_button("open", IconName::FilePlus, "Open", false, cx.listener(|a, _, w, cx| a.ask_files(false, w, cx)))).child(rail_button("folder", IconName::FolderPlus, "Folder", false, cx.listener(|a, _, w, cx| a.ask_files(true, w, cx)))).child(rail_button("pc", IconName::Monitor, "This PC", false, cx.listener(|a, _, _, cx| a.open_windows(&[0, 1, 2, 3], cx)))).child(rail_button("create", IconName::Plus, "Create", false, cx.listener(|a, _, w, cx| a.start_create(w, cx))));
        let bar = TitleBar::new().h(px(52.)).child(h_flex().w_full().h_full().gap(px(10.)).pl(px(8.)).child(mark(Rune::Algiz, 24.)).child(div().w(px(150.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("RuneVault")).child(div().flex_1())
            .when(any, |d| d.child(h_flex().w(px(470.)).flex_shrink(1.).min_w(px(220.)).occlude().child(Input::new(&self.search).cleanable(true).aria_label("Search").rounded_full().bg(sheen(0.055)).prefix(Icon::new(IconName::Search).size(px(15.)).text_color(hue(MUTED, 1.)))))).child(div().flex_1()).child(div().w(px(120.))));
        let high = f32::from(w.viewport_size().height);
        let tall = (high * 0.36 - (740. - high).max(0.) * 0.35).clamp(160., 420.);
        let main = if any { v_flex().flex_1().min_w_0().h_full().gap(px(8.)).pr(px(14.)).child(self.tabs(cx)).child(self.strip(cx)).child(self.filters(cx)).children(self.notes(cx)).child(self.list(cx)).children(self.detail(tall, cx)).child(self.status()) } else { v_flex().flex_1().min_w_0().h_full().pr(px(14.)).child(self.welcome(cx)).child(self.status()) };
        div().id("runevault").key_context("RuneVault").track_focus(&self.focus).size_full().relative().text_color(hue(TEXT, 1.))
            .on_action(cx.listener(|a, _: &OpenFiles, w, cx| a.ask_files(false, w, cx))).on_action(cx.listener(|a, _: &OpenFolder, w, cx| a.ask_files(true, w, cx))).on_action(cx.listener(|a, _: &Create, w, cx| if a.busy.is_none() { a.start_create(w, cx) })).on_action(cx.listener(|a, _: &SaveAs, w, cx| if a.form.is_none() { a.start_save(w, cx) }))
            .on_action(cx.listener(|a, _: &Find, w, cx| if a.form.is_none() { a.search.update(cx, |s, cx| s.focus(w, cx)); w.dispatch_action(Box::new(gpui_kit::component::input::SelectAll), cx); }))
            .on_action(cx.listener(|a, _: &CloseTab, w, cx| if let Tab::One(id) = a.tab && a.form.is_none() { a.close(id, w, cx) })).on_action(cx.listener(|a, _: &NextTab, _, cx| { let mut all: Vec<Tab> = a.sources.iter().map(|s| Tab::One(s.id)).collect(); if all.len() > 1 { all.insert(0, Tab::All); } if let Some(i) = all.iter().position(|t| *t == a.tab) { let t = all[(i + 1) % all.len()]; a.go_tab(t, cx); } }))
            .on_action(cx.listener(|a, _: &Up, _, cx| a.move_by(-1, cx))).on_action(cx.listener(|a, _: &Down, _, cx| a.move_by(1, cx))).on_action(cx.listener(move |a, _: &PageUp, _, cx| a.move_by(-page, cx))).on_action(cx.listener(move |a, _: &PageDown, _, cx| a.move_by(page, cx))).on_action(cx.listener(|a, _: &Top, _, cx| a.move_by(-1_000_000, cx))).on_action(cx.listener(|a, _: &Bottom, _, cx| a.move_by(1_000_000, cx)))
            .on_action(cx.listener(|a, _: &Back, w, cx| if a.form.is_some() { if a.busy.is_none() { a.hide_form(w, cx) } } else { a.picked.clear(); cx.notify(); }))
            .on_mouse_move(cx.listener(|a, e: &MouseMoveEvent, _, cx| if a.drag { if e.dragging() { a.drag_to(e.position, cx) } else { a.drag = false; cx.notify(); } })).on_mouse_up(MouseButton::Left, cx.listener(|a, _, _, cx| if a.drag { a.drag = false; cx.notify(); }))
            .on_drop(cx.listener(|a, p: &ExternalPaths, w, cx| a.open(p.paths().to_vec(), w, cx)))
            .child(ambient()).child(v_flex().size_full().relative().child(bar).child(h_flex().flex_1().min_h_0().w_full().items_start().child(rail).child(main))).children(self.form(cx))
    }
}

pub fn run() {
    gpui_kit::application().with_assets(RuneAssets).run(|cx| {
        gpui_kit::init(cx); apply(cx); let here = Some("RuneVault");
        cx.bind_keys([KeyBinding::new("ctrl-o", OpenFiles, None), KeyBinding::new("ctrl-shift-o", OpenFolder, None), KeyBinding::new("ctrl-n", Create, None), KeyBinding::new("ctrl-s", SaveAs, None), KeyBinding::new("ctrl-f", Find, None), KeyBinding::new("ctrl-w", CloseTab, None), KeyBinding::new("ctrl-tab", NextTab, None),
            KeyBinding::new("up", Up, here), KeyBinding::new("down", Down, here), KeyBinding::new("pageup", PageUp, here), KeyBinding::new("pagedown", PageDown, here), KeyBinding::new("home", Top, here), KeyBinding::new("end", Bottom, here), KeyBinding::new("escape", Back, here)]);
        cx.on_window_closed(|cx, _| if cx.windows().is_empty() { cx.quit() }).detach();
        let paths: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).map(|p| std::path::absolute(&p).unwrap_or(p)).collect();
        let options = window_options("RuneVault", cx);
        gpui_kit::open_window(options, cx, move |w, cx| cx.new(|cx| { let a = RuneVault::new(w, cx); if !paths.is_empty() { cx.defer_in(w, move |a: &mut RuneVault, w, cx| a.open(paths, w, cx)); } a })).detach();
        cx.activate(true);
    });
}
