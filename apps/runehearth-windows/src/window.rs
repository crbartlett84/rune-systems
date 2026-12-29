use gpui_kit::component::{Disableable as _, Icon, Sizable as _, TitleBar, WindowExt as _, button::{Button, ButtonVariants as _}, date_picker::{DatePicker, DatePickerEvent, DatePickerState}, h_flex, input::{Input, InputEvent, InputState, Textarea, TextareaState}, menu::{DropdownMenu as _, PopupMenuItem}, notification::Notification, scroll::ScrollableElement as _, switch::Switch, v_flex};
use gpui_kit::assets::IconName;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use hearth::{api::{self, Fail, News, Server, quote}, keep::{self, Keep}, shell::{self, Ask, Tray}, words::{self, *}};
use jiff::civil::Date;
use raw_window_handle::{HasWindowHandle, RawWindowHandle};
use rune_ui::*;
use serde_json::{Value, json};
use std::{collections::HashMap, path::PathBuf, sync::{Arc, atomic::{AtomicU64, Ordering::SeqCst}, mpsc::{self, Receiver, Sender}}, time::{Duration, Instant, SystemTime, UNIX_EPOCH}};

actions!(runehearth, [GoToday, GoBoards, GoChat, GoSettings, AddThing, Find, Back]);

#[derive(Clone, Copy, PartialEq)] enum Page { Today, Boards, Chat, Settings }
#[derive(Clone, PartialEq)] enum Line { Trying, Here, Gone(String) }
/// What to fetch again.
const ME: u16 = 1; const HOME: u16 = 2; const BOARD: u16 = 4; const CHATS: u16 = 8; const CHAT: u16 = 16; const ITEM: u16 = 32; const TIMERS: u16 = 64; const SKY: u16 = 128; const ALL: u16 = 255;

/// The parts of a thing that are typed.
struct Sheet { name: Entity<InputState>, date: Entity<DatePickerState>, step: Entity<InputState>, comment: Entity<InputState>, cells: Vec<(String, String, Entity<InputState>)>, _subs: Vec<Subscription> }

pub struct RuneHearth {
    srv: Option<Server>, keep: Keep, tray: Tray, page: Page, line: Line, h24: bool, hwnd: isize,
    me: Value, home: Value, sky: Value, board: Value, chats: Value, detail: Value, timers: Value, msgs: Vec<Value>, reads: Value, earlier: bool,
    board_id: i64, chat_id: i64, item_id: i64, whose: i64, done_too: bool,
    turn: Arc<AtomicU64>, news: (Sender<(u64, News)>, Receiver<(u64, News)>), want: u16, busy: bool, loads: u64, retry: Option<Instant>, /** What a failed load still owes. */ owed: u16, ahead: i64,
    /// Ticked here before the server has said so, and the load that will know better.
    ticked: HashMap<i64, (bool, Option<u64>)>,
    pics: HashMap<String, Option<Arc<RenderImage>>>, big: Option<(String, String)>,
    at: Entity<InputState>, who: Entity<InputState>, pass: Entity<InputState>, wrong: Option<String>, joining: bool, /** Changing what was typed gives up on the try under way. */ tries: u64, fresh: Option<String>,
    search: Entity<InputState>, hits: Option<(String, Vec<Value>)>, add: Entity<InputState>, add_to: Option<String>, sheet: Option<Sheet>, say: Entity<TextareaState>, files: Vec<PathBuf>, sending: bool,
    timing: bool, timer_name: Entity<InputState>, timer_mins: Entity<InputState>, starts: bool, last: i64, second: i64, chat_end: ScrollHandle, focus: FocusHandle, _subs: Vec<Subscription>,
}

fn now() -> i64 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) }
fn color(v: &Value) -> u32 { match v.as_str().unwrap_or("") { "ember" => EMBER, "green" => NEW, "yellow" => CHANGED, "red" => GONE, "violet" => 0xa884ff, "pink" => 0xff7ac2, "teal" => 0x2fd4d0, "lime" => 0xb4e34d, "slate" => 0x8b97ad, _ => VOLT } }
/// A colour lightened enough to read as text.
fn pale(c: u32) -> u32 { [16, 8, 0].iter().fold(0, |o, s| { let v = (c >> s) & 255; o | ((v * 65 + 255 * 35) / 100) << s }) }
fn txt(v: &Value) -> &str { v.as_str().unwrap_or("") }
fn num(v: &Value) -> i64 { v.as_i64().unwrap_or(0) }
fn arr(v: &Value) -> &[Value] { v.as_array().map_or(&[], |a| a) }
fn quiet(s: impl Into<SharedString>) -> Div { div().text_size(px(12.5)).text_color(hue(MUTED, 1.)).child(s.into()) }
fn title(s: impl Into<SharedString>) -> Div { div().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child(s.into()) }
fn pane() -> Div { glass().w_full().flex_shrink_0().p(px(16.)) }
fn dot(c: u32) -> Div { div().size(px(9.)).flex_shrink_0().rounded_full().bg(hue(c, 1.)).shadow(glow(c, 0.6)) }
fn face(p: &Value, size: f32) -> Div { let c = color(&p["color"]); div().size(px(size)).flex_shrink_0().rounded_full().flex().items_center().justify_center().bg(hue(c, 0.24)).border_1().border_color(hue(c, 0.75)).text_color(hue(pale(c), 1.)).text_size(px(size * 0.42)).font_weight(FontWeight::SEMIBOLD).child(initials(txt(&p["name"]))) }
fn board_link(base: &str, to: &str) -> String { format!("{base}/#{to}") }
fn picture(b: &[u8]) -> Option<Arc<RenderImage>> {
    let mut r = image::ImageReader::new(std::io::Cursor::new(b)).with_guessed_format().ok()?; let mut l = image::Limits::default(); l.max_alloc = Some(400 << 20); l.max_image_width = Some(20_000); l.max_image_height = Some(20_000); r.limits(l);
    let mut d = r.into_decoder().ok()?; let way = image::ImageDecoder::orientation(&mut d).ok();
    let mut i = image::DynamicImage::from_decoder(d).ok()?; if let Some(o) = way { i.apply_orientation(o); } if i.width().max(i.height()) > 2400 { i = i.thumbnail(2400, 2400); }
    let mut i = i.into_rgba8(); for p in i.pixels_mut() { p.0.swap(0, 2); } Some(Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(image::Frame::new(i), 1))))
}
/// The web addresses in a message.
fn links(t: &str) -> Vec<String> { t.split_whitespace().map(|w| w.trim_matches(|c| "()<>[]\"'.,;!?".contains(c))).filter(|w| w.starts_with("https://") || w.starts_with("http://")).map(String::from).collect() }

impl RuneHearth {
    fn new(tray: Tray, keep: Keep, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let mut field = |hint: &'static str, secret: bool| cx.new(|cx| InputState::new(w, cx).placeholder(hint).masked(secret));
        let (at, who, pass, search, add, timer_name, timer_mins) = (field("home.example.com or 192.168.1.20:8080", false), field("Your name", false), field("Password", true), field("Search every board", false), field("Add something", false), field("What it's for", false), field("Minutes", false));
        let say = cx.new(|cx| TextareaState::new(w, cx).placeholder("Say something").auto_grow(1, 6).submit_on_enter(true)); if !keep.server.is_empty() { at.update(cx, |s, cx| s.set_value(keep.server.clone(), w, cx)); who.update(cx, |s, cx| s.set_value(keep.name.clone(), w, cx)); }
        let mut subs = vec![]; for e in [&at, &who, &pass] { subs.push(cx.subscribe_in(e, w, |a: &mut Self, _, e: &InputEvent, w, cx| match e { InputEvent::PressEnter { .. } => a.join(w, cx), InputEvent::Change => { a.wrong = None; a.fresh = None; if a.joining { a.joining = false; a.tries += 1; } cx.notify(); } _ => {} })); }
        subs.push(cx.subscribe_in(&search, w, |a: &mut Self, _, e: &InputEvent, w, cx| if let InputEvent::Change = e { a.look(w, cx) }));
        subs.push(cx.subscribe_in(&add, w, |a: &mut Self, _, e: &InputEvent, w, cx| match e { InputEvent::PressEnter { .. } => a.add_here(w, cx), InputEvent::Blur if a.add.read(cx).value().trim().is_empty() => { a.add_to = None; cx.notify(); } _ => {} }));
        subs.push(cx.subscribe_in(&say, w, |a: &mut Self, _, e: &InputEvent, w, cx| if let InputEvent::PressEnter { shift: false, .. } = e { a.send(w, cx) }));
        for e in [&timer_name, &timer_mins] { subs.push(cx.subscribe_in(e, w, |a: &mut Self, _, e: &InputEvent, w, cx| if let InputEvent::PressEnter { .. } = e { a.start_timer(None, w, cx) })); }
        subs.push(cx.observe_window_activation(w, |a: &mut Self, w, cx| if w.is_window_active() { a.seen(w, cx) }));
        cx.spawn_in(w, async move |this, cx| loop { cx.background_executor().timer(Duration::from_millis(80)).await; if this.update_in(cx, |a, w, cx| a.tick(w, cx)).is_err() { break; } }).detach();
        let hwnd = match HasWindowHandle::window_handle(w).map(|h| h.as_raw()) { Ok(RawWindowHandle::Win32(h)) => h.hwnd.get(), _ => 0 }; let focus = cx.focus_handle(); focus.focus(w, cx);
        let (me, main) = (cx.entity().downgrade(), Window::window_handle(w)); cx.on_system_notification_response(move |r, cx| { let to = r.tag.split('\n').next_back().unwrap_or("").to_string(); main.update(cx, |_, w, cx| me.update(cx, |a, cx| { a.front(w); a.go_to(&to, w, cx); })).ok().map(|r| r.ok()); });
        let me = cx.entity().downgrade(); w.on_window_should_close(cx, move |w, cx| me.update(cx, |a, cx| a.leave(w, cx)).unwrap_or(true));
        let mut a = Self { srv: None, tray, page: Page::Today, line: Line::Trying, h24: keep::clock24(), hwnd, me: Value::Null, home: Value::Null, sky: Value::Null, board: Value::Null, chats: Value::Null, detail: Value::Null, timers: Value::Null, msgs: vec![], reads: Value::Null, earlier: false, board_id: 0, chat_id: 0, item_id: 0, whose: 0, done_too: false, turn: Arc::new(AtomicU64::new(0)), news: mpsc::channel(), want: 0, busy: false, loads: 0, retry: None, owed: 0, ahead: 0, ticked: HashMap::new(), pics: HashMap::new(), big: None, at, who, pass, wrong: None, joining: false, tries: 0, fresh: None, search, hits: None, add, add_to: None, sheet: None, say, files: vec![], sending: false, timing: false, timer_name, timer_mins, starts: keep::starts_with_windows(), last: now(), second: 0, chat_end: ScrollHandle::new(), focus, _subs: subs, keep };
        if !a.keep.token.is_empty() && !a.keep.server.is_empty() { let s = Server::new(&a.keep.server, &a.keep.token); a.enter(s, w, cx); } else { a.knock(w, cx); } a
    }

    // Signing in and out.
    /// Puts the cursor in the first empty box.
    fn knock(&self, w: &mut Window, cx: &mut Context<Self>) { let e = [&self.at, &self.who].into_iter().find(|e| e.read(cx).value().is_empty()).unwrap_or(&self.pass).clone(); e.update(cx, |s, cx| s.focus(w, cx)); }
    fn join(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.joining || self.srv.is_some() { return; } let (at, who, pass) = (self.at.read(cx).value().to_string(), self.who.read(cx).value().trim().to_string(), self.pass.read(cx).value().to_string());
        if at.trim().is_empty() { self.wrong = Some("Type where your RuneHearth is.".into()); return cx.notify(); }
        self.joining = true; self.tries += 1; let turn = self.tries; self.wrong = None; self.fresh = None; cx.notify(); let device = format!("{}, Windows app", keep::pc_name());
        cx.spawn_in(w, async move |this, cx| {
            let got = cx.background_executor().spawn(async move { let (base, new) = api::find(&at)?; if new { return Ok((base, None)); } if who.is_empty() || pass.is_empty() { return Err(Fail::Said("Found it. Now your name and password.".into())); } Server::sign_in(&base, &who, &pass, &device).map(|x| (base, Some(x))) }).await;
            this.update_in(cx, |a, w, cx| { if a.tries != turn || a.srv.is_some() { if let Ok((_, Some((s, _)))) = got { cx.background_executor().spawn(async move { s.ask("POST", "sign-out", None).ok(); }).detach(); } return; } a.joining = false; match got {
                Ok((base, None)) => a.fresh = Some(base),
                Ok((base, Some((s, me)))) => { a.keep.server = base; a.keep.token = s.token().into(); a.keep.name = txt(&me["name"]).into(); a.pass.update(cx, |s, cx| s.set_value("", w, cx)); a.focus.focus(w, cx); a.store(w, cx); a.enter(s, w, cx); }
                Err(f) => a.wrong = Some(f.words()),
            } cx.notify(); }).ok();
        }).detach();
    }
    fn enter(&mut self, s: Server, w: &mut Window, cx: &mut Context<Self>) { if self.keep.notify { self.belong(w, cx); } self.srv = Some(s); self.line = Line::Trying; self.listen(); self.load(ALL, w, cx); }
    /// Being in the Start menu is what lets notifications show.
    fn belong(&self, w: &mut Window, cx: &mut Context<Self>) { cx.spawn_in(w, async move |_, cx| { if let Err(m) = cx.background_executor().spawn(async { keep::in_start_menu() }).await { cx.update(|w, cx| w.push_notification(Notification::error(format!("RuneHearth couldn't be put in the Start menu, so Windows won't show its notifications. {m}")), cx)).ok(); } }).detach(); }
    fn listen(&mut self) { if let Some(s) = &self.srv { let t = self.turn.fetch_add(1, SeqCst) + 1; api::listen(s.clone(), t, self.turn.clone(), self.news.0.clone()); } }
    /// Forgets the sign-in and everything that came with it.
    fn out(&mut self, why: Option<String>, w: &mut Window, cx: &mut Context<Self>) {
        self.turn.fetch_add(1, SeqCst); self.srv = None; self.keep.token.clear(); self.sheet = None; self.store(w, cx); for v in [&mut self.me, &mut self.home, &mut self.sky, &mut self.board, &mut self.chats, &mut self.detail, &mut self.timers, &mut self.reads] { *v = Value::Null; }
        self.msgs.clear(); self.pics.clear(); self.ticked.clear(); self.files.clear(); self.hits = None; self.big = None; (self.board_id, self.chat_id, self.item_id, self.whose, self.want, self.page) = (0, 0, 0, 0, 0, Page::Today); self.busy = false; self.sending = false; self.wrong = why; self.tray.tip("RuneHearth"); self.say.update(cx, |s, cx| s.set_value("", w, cx)); self.search.update(cx, |s, cx| s.set_value("", w, cx)); self.at.update(cx, |s, cx| s.set_value(self.keep.server.clone(), w, cx)); self.who.update(cx, |s, cx| s.set_value(self.keep.name.clone(), w, cx)); self.knock(w, cx); cx.notify();
    }
    fn sign_out(&mut self, w: &mut Window, cx: &mut Context<Self>) { if let Some(s) = self.srv.clone() { cx.background_executor().spawn(async move { s.ask("POST", "sign-out", None).ok(); }).detach(); } self.out(None, w, cx); }
    fn store(&self, w: &mut Window, cx: &mut Context<Self>) { if let Err(m) = self.keep.save() { w.push_notification(Notification::error(m), cx); } }
    /// The window is closing. True lets it.
    fn leave(&mut self, w: &mut Window, cx: &mut Context<Self>) -> bool {
        self.commit(w, cx); if self.srv.is_some() && self.keep.stay { shell::show(self.hwnd, false); return false; } self.tray.end(); cx.quit(); true
    }

    // Keeping up with the server.
    fn load(&mut self, what: u16, w: &mut Window, cx: &mut Context<Self>) {
        self.want |= what; if self.busy || self.want == 0 { return; } let Some(s) = self.srv.clone() else { return }; let what = std::mem::take(&mut self.want); self.busy = true; self.loads += 1; let turn = self.loads; let (b, c, i) = (self.board_id, self.chat_id, self.item_id);
        let list: Vec<(u16, i64, String)> = [(ME, 0, "me".to_string()), (HOME, 0, "home".into()), (BOARD, b, format!("boards/{b}")), (CHATS, 0, "chats".into()), (CHAT, c, format!("chats/{c}")), (ITEM, i, format!("items/{i}")), (TIMERS, 0, "timers".into()), (SKY, 0, "weather".into())].into_iter().filter(|x| what & x.0 != 0 && (x.1 != 0 || !matches!(x.0, BOARD | CHAT | ITEM))).collect();
        cx.spawn_in(w, async move |this, cx| {
            let base = s.token().to_string(); let got = cx.background_executor().spawn(async move { let mut v = vec![]; for (bit, id, p) in list { let r = s.get(&p); let stop = matches!(r, Err(Fail::Away(_) | Fail::SignedOut)); v.push((bit, id, r)); if stop { break; } } v }).await;
            this.update_in(cx, |a, w, cx| { if a.srv.as_ref().is_some_and(|s| s.token() == base) { a.busy = false; a.take(what, turn, got, w, cx); a.load(0, w, cx); } }).ok();
        }).detach();
    }
    fn take(&mut self, what: u16, turn: u64, got: Vec<(u16, i64, Result<Value, Fail>)>, w: &mut Window, cx: &mut Context<Self>) {
        for (bit, id, r) in got {
            let v = match r {
                Ok(v) => v, Err(Fail::SignedOut) => return self.out(Some("You've been signed out. Sign in again.".into()), w, cx),
                // Asked for again shortly, and by the live connection when it's back.
                Err(Fail::Away(m)) => { if self.line != Line::Here { self.line = Line::Gone(m); } self.owed |= what; self.retry = Some(Instant::now() + Duration::from_secs(4)); break; }
                Err(Fail::Said(m)) => { match bit { BOARD if id == self.board_id => { self.board_id = 0; self.board = Value::Null; } ITEM if id == self.item_id => self.shut(), CHAT if id == self.chat_id => { self.chat_id = 0; self.msgs.clear(); } _ => continue } w.push_notification(Notification::error(m), cx); continue; }
            };
            match bit {
                ME => { if v["timers"].is_object() { self.clock(&v["timers"]); self.timers = v["timers"].clone(); } self.me = v; let n = num(&self.me["unread"]); self.tray.tip(&if n > 0 { format!("RuneHearth: {}", plural(n as usize, "unread message")) } else { "RuneHearth".into() }); }
                HOME => self.home = v, SKY => self.sky = v, CHATS => { self.chats = v; if self.page == Page::Chat && self.chat_id == 0 && let Some(c) = arr(&self.chats).first() { let c = num(&c["id"]); self.open_chat(c, w, cx); } }
                TIMERS => { self.clock(&v); self.timers = v; }
                BOARD if id == self.board_id => self.board = v,
                ITEM if id == self.item_id => { self.detail = v; self.fill(w, cx); }
                CHAT if id == self.chat_id => {
                    let had = self.msgs.last().map_or(0, |m| num(&m["id"])); let new = arr(&v["messages"]).to_vec(); let first = new.first().map_or(i64::MAX, |m| num(&m["id"])); self.earlier = self.earlier || (self.msgs.is_empty() && new.len() >= 60); if new.is_empty() { self.msgs.clear(); }
                    self.msgs.retain(|m| num(&m["id"]) < first); self.msgs.extend(new); self.reads = v["read"].clone(); if self.msgs.last().map_or(0, |m| num(&m["id"])) != had { self.chat_end.scroll_to_bottom(); } self.fetch_pics(cx); self.seen(w, cx);
                }
                _ => {}
            }
        }
        self.ticked.retain(|_, (_, n)| n.is_none_or(|n| n > turn)); cx.notify();
    }
    fn clock(&mut self, v: &Value) { if let Some(n) = v["now"].as_i64() { self.ahead = n - now(); } }
    fn tick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        // A long gap means the PC slept, and the old connection may be dead without knowing.
        let t = now(); if t - self.last > 30_000 && self.srv.is_some() { self.listen(); self.load(ALL, w, cx); } self.last = t;
        while let Some(a) = self.tray.asked() { match a {
            Ask::Open => self.front(w), Ask::Add => self.quick(w, cx),
            Ask::Taken => { self.keep.hotkey = false; self.store(w, cx); w.push_notification(Notification::info("Another program already uses Ctrl+Alt+H, so it's off here."), cx); cx.notify(); }
            Ask::Quit => { self.commit(w, cx); self.tray.end(); cx.quit(); }
        } }
        // Shortcuts need something in the window to have the keyboard.
        if w.focused(cx).is_none() { self.focus.focus(w, cx); }
        let mut what = 0;
        while let Ok((turn, n)) = self.news.1.try_recv() {
            if turn != self.turn.load(SeqCst) { continue; }
            match n {
                News::Here => { self.line = Line::Here; what |= ALL; } News::Gone(Fail::SignedOut) => return self.out(Some("You've been signed out. Sign in again.".into()), w, cx), News::Gone(f) => self.line = Line::Gone(f.words()),
                News::Change { board, item } => { what |= ME | HOME; if board == self.board_id || board == 0 { what |= BOARD; } if item == self.item_id || item == 0 { what |= ITEM; } if board == 0 { what |= CHATS; } }
                News::Chat(c) => { what |= ME | CHATS; if c == self.chat_id { what |= CHAT; } } News::Timers => what |= TIMERS,
                News::Note { title, text, to, tag } => self.tell(title, text, to, tag, w, cx),
            } cx.notify();
        }
        if self.retry.is_some_and(|r| Instant::now() >= r) { what |= std::mem::take(&mut self.owed); self.retry = None; }
        if what != 0 { self.load(what, w, cx); }
        if t / 1000 != self.second { self.second = t / 1000; let t = t + self.ahead; if shell::visible(self.hwnd) && arr(&self.timers["timers"]).iter().any(|x| x["left"].is_null() && num(&x["ends"]) > t - 2000) { cx.notify(); } }
    }
    /// Shows a notification: in the window if it's being used, from Windows if not.
    fn tell(&mut self, title: String, text: String, to: String, tag: String, w: &mut Window, cx: &mut Context<Self>) {
        let using = w.is_window_active() && shell::visible(self.hwnd); if using && self.page == Page::Chat && to == format!("chat-{}", self.chat_id) { return; }
        if using { let me = cx.entity().downgrade(); w.push_notification(Notification::new().title(title).message(text).on_click(move |_, w, cx| { let to = to.clone(); me.update(cx, |a, cx| a.go_to(&to, w, cx)).ok(); }), cx); } else if self.keep.notify { cx.show_system_notification(SystemNotification { tag: format!("{tag}\n{to}").into(), title: title.into(), body: text.into(), actions: vec![] }); shell::chime(); }
    }
    fn front(&self, w: &mut Window) { shell::show(self.hwnd, true); w.activate_window(); }
    /// Does something on the server, then what comes after it if that worked.
    fn act(&mut self, how: &'static str, path: String, body: Value, w: &mut Window, cx: &mut Context<Self>, after: impl FnOnce(&mut Self, Result<Value, Fail>, &mut Window, &mut Context<Self>) + 'static) {
        let Some(s) = self.srv.clone() else { return }; let mine = s.token().to_string();
        cx.spawn_in(w, async move |this, cx| {
            let r = cx.background_executor().spawn(async move { s.ask(how, &path, Some(&body)) }).await;
            this.update_in(cx, |a, w, cx| { if a.srv.as_ref().is_none_or(|s| s.token() != mine) { return; } match &r { Err(Fail::SignedOut) => return a.out(Some("You've been signed out. Sign in again.".into()), w, cx), Err(f) => w.push_notification(Notification::error(f.words()), cx), _ => {} } after(a, r, w, cx); cx.notify(); }).ok();
        }).detach();
    }
    fn put(&mut self, id: i64, body: Value, w: &mut Window, cx: &mut Context<Self>) { self.act("PATCH", format!("items/{id}"), body, w, cx, |a, _, w, cx| a.load(HOME | BOARD | ITEM | ME, w, cx)); }

    // Doing things.
    fn finish(&mut self, item: &Value, w: &mut Window, cx: &mut Context<Self>) {
        let (id, name) = (num(&item["id"]), txt(&item["name"]).to_string()); if self.ticked.get(&id).is_some_and(|t| t.1.is_none()) { return; } let done = !self.is_done(item); self.ticked.insert(id, (done, None)); cx.notify();
        self.act("PATCH", format!("items/{id}"), json!({ "done": done }), w, cx, move |a, r, w, cx| match r {
            Ok(v) => { a.ticked.insert(id, (done, Some(a.loads + 1))); if done { let next = v["next"].as_str().map(|d| a.day_in(d)); a.undoable(match next { Some(d) => format!("{name} is done. Next one {d}."), None => format!("{name} is done.") }, num(&v["undo"]), w, cx); } a.load(HOME | BOARD | ITEM | ME, w, cx); }
            Err(_) => { a.ticked.remove(&id); }
        });
    }
    fn undoable(&mut self, words: String, undo: i64, w: &mut Window, cx: &mut Context<Self>) {
        if undo == 0 { return w.push_notification(Notification::success(words), cx); } let me = cx.entity().downgrade();
        w.push_notification(Notification::success(words).action(move |_, _, cx| { let me = me.clone(); Button::new("undo").small().secondary().label("Undo").on_click(cx.listener(move |n, _, w, cx| { n.dismiss(w, cx); me.update(cx, |a, cx| { a.focus.focus(w, cx); a.act("POST", format!("undo/{undo}"), json!({}), w, cx, |a, _, w, cx| a.load(HOME | BOARD | ITEM | ME, w, cx)); }).ok(); })) }).timeout(Some(Duration::from_secs(7))), cx);
    }
    fn is_done(&self, item: &Value) -> bool { self.ticked.get(&num(&item["id"])).map_or(item["done"] == true, |t| t.0) }
    fn add_here(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let name = self.add.read(cx).value().trim().to_string(); let Some(g) = self.add_to.clone() else { return }; if name.is_empty() || self.board_id == 0 { return; } self.add.update(cx, |s, cx| s.set_value("", w, cx)); let back = name.clone();
        self.act("POST", format!("boards/{}/items", self.board_id), json!({ "name": name, "group": g }), w, cx, move |a, r, w, cx| if r.is_ok() { a.load(BOARD | ME, w, cx) } else if a.add.read(cx).value().is_empty() { a.add.update(cx, |s, cx| s.set_value(back, w, cx)); });
    }
    /// The small window for adding something from anywhere.
    fn quick(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.srv.is_none() || self.kid() { return self.front(w); } let boards: Vec<(i64, String, u32)> = arr(&self.me["boards"]).iter().filter(|b| b["archived"] != true).map(|b| (num(&b["id"]), txt(&b["name"]).to_string(), color(&b["color"]))).collect(); if boards.is_empty() { return self.front(w); }
        for o in cx.windows() { if let Some(o) = o.downcast::<gpui_kit::component::Root>() && o.window_id() != Window::window_handle(w).window_id() { o.update(cx, |_, w, _| w.activate_window()).ok(); return; } }
        let (s, main) = (self.srv.clone().unwrap(), cx.entity().downgrade()); let board = if boards.iter().any(|b| b.0 == self.keep.board) { self.keep.board } else { boards[0].0 }; let today = self.today();
        cx.defer(move |cx| {
            let mut o = window_options("Add to RuneHearth", cx); o.window_bounds = Some(WindowBounds::Windowed(Bounds::centered(None, size(px(560.), px(232.)), cx))); o.window_min_size = None; o.is_resizable = false; o.is_minimizable = false; o.kind = WindowKind::PopUp;
            gpui_kit::open_window(o, cx, move |w, cx| cx.new(|cx| Quick::new(s, main, boards, board, today, w, cx))).detach();
        });
    }
    fn start_timer(&mut self, mins: Option<i64>, w: &mut Window, cx: &mut Context<Self>) {
        let typed = self.timer_mins.read(cx).value().trim().replace(',', "."); let secs = match mins { Some(m) => m * 60, None => match typed.parse::<f64>() { Ok(m) if m > 0. && m <= 1440. => (m * 60.).round() as i64, _ => return w.push_notification(Notification::error("Type how many minutes, up to 1,440."), cx) } };
        let name = self.timer_name.read(cx).value().trim().to_string(); self.act("POST", "timers".into(), json!({ "name": name, "secs": secs }), w, cx, |a, r, w, cx| if r.is_ok() { a.timing = false; for f in [a.timer_name.clone(), a.timer_mins.clone()] { f.update(cx, |s, cx| s.set_value("", w, cx)); } a.load(TIMERS, w, cx); });
    }
    fn timer(&mut self, id: i64, body: Value, w: &mut Window, cx: &mut Context<Self>) { self.act("POST", format!("timers/{id}"), body, w, cx, |a, _, w, cx| a.load(TIMERS, w, cx)); }

    // Getting around.
    fn go(&mut self, p: Page, w: &mut Window, cx: &mut Context<Self>) {
        if self.srv.is_none() { return; } if self.hits.is_some() { self.search.update(cx, |s, cx| s.set_value("", w, cx)); self.hits = None; } if p == Page::Boards && self.page == Page::Boards { self.board_id = 0; self.board = Value::Null; }
        self.page = p; if p == Page::Chat { self.close_sheet(w, cx); if self.chat_id == 0 && let Some(c) = arr(&self.chats).first() { let c = num(&c["id"]); self.open_chat(c, w, cx); } self.chat_end.scroll_to_bottom(); self.say.update(cx, |s, cx| s.focus(w, cx)); self.seen(w, cx); } cx.notify();
    }
    fn go_to(&mut self, to: &str, w: &mut Window, cx: &mut Context<Self>) { match to.split_once('-').and_then(|(k, n)| Some((k, n.parse::<i64>().ok()?))) { Some(("chat", n)) => { self.go(Page::Chat, w, cx); self.open_chat(n, w, cx); } Some(("item", n)) => { if self.page == Page::Chat { self.go(Page::Today, w, cx); } self.open(n, w, cx); } _ => self.go(Page::Today, w, cx) } }
    fn open_board(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) { if self.board_id != id { self.board = Value::Null; self.add_to = None; self.done_too = false; } self.board_id = id; self.page = Page::Boards; self.load(BOARD, w, cx); cx.notify(); }
    fn open_chat(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) { if self.chat_id != id { self.msgs.clear(); self.reads = Value::Null; self.earlier = false; self.files.clear(); self.say.update(cx, |s, cx| s.set_value("", w, cx)); } self.chat_id = id; if self.page == Page::Chat { self.say.update(cx, |s, cx| s.focus(w, cx)); } self.load(CHAT, w, cx); cx.notify(); }
    fn open(&mut self, id: i64, w: &mut Window, cx: &mut Context<Self>) { if self.item_id == id { return; } self.close_sheet(w, cx); self.item_id = id; self.load(ITEM, w, cx); cx.notify(); }
    fn shut(&mut self) { self.item_id = 0; self.detail = Value::Null; self.sheet = None; }
    fn close_sheet(&mut self, w: &mut Window, cx: &mut Context<Self>) { if self.item_id != 0 { self.commit(w, cx); self.shut(); self.focus.focus(w, cx); } cx.notify(); }
    fn back(&mut self, w: &mut Window, cx: &mut Context<Self>) { if self.big.is_some() { self.big = None } else if self.timing { self.timing = false } else if self.item_id != 0 { self.close_sheet(w, cx) } else if self.hits.is_some() { self.hits = None; self.search.update(cx, |s, cx| s.set_value("", w, cx)); } else if self.add_to.is_some() { self.add_to = None } else if self.page == Page::Boards { self.board_id = 0; self.board = Value::Null; } self.focus.focus(w, cx); cx.notify(); }
    fn look(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let q = self.search.read(cx).value().trim().to_string(); if q.is_empty() { self.hits = None; if self.page == Page::Chat { self.close_sheet(w, cx); } return cx.notify(); } let Some(s) = self.srv.clone() else { return };
        cx.spawn_in(w, async move |this, cx| {
            cx.background_executor().timer(Duration::from_millis(220)).await; if !this.read_with(cx, |a, cx| a.search.read(cx).value().trim() == q).unwrap_or(false) { return; } let q2 = q.clone(); let r = cx.background_executor().spawn(async move { s.get(&format!("search?q={}", quote(&q2))) }).await;
            this.update_in(cx, |a, w, cx| if a.search.read(cx).value().trim() == q { match r { Ok(v) => a.hits = Some((q, arr(&v).to_vec())), Err(f) => w.push_notification(Notification::error(f.words()), cx) } cx.notify(); }).ok();
        }).detach();
    }

    // Chat.
    /// Marks what's on the screen as read.
    fn seen(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::Chat || self.chat_id == 0 || !w.is_window_active() || !shell::visible(self.hwnd) { return; } let Some(last) = self.msgs.last().map(|m| num(&m["id"])) else { return }; let me = num(&self.me["me"]["id"]);
        if me == 0 || arr(&self.reads).iter().any(|r| num(&r[0]) == me && num(&r[1]) >= last) { return; } if let Some(r) = self.reads.as_array_mut() { r.retain(|r| num(&r[0]) != me); r.push(json!([me, last])); } let c = self.chat_id; cx.dismiss_system_notification(&format!("chat-{c}\nchat-{c}")).detach(); self.act("POST", format!("chats/{}/read", self.chat_id), json!({ "to": last }), w, cx, |a, _, w, cx| a.load(ME | CHATS, w, cx));
    }
    fn older(&mut self, w: &mut Window, cx: &mut Context<Self>) { let Some(b) = self.msgs.first().map(|m| num(&m["id"])) else { return }; let c = self.chat_id; self.act("GET", format!("chats/{c}?before={b}"), Value::Null, w, cx, move |a, r, _, cx| if let Ok(v) = r && a.chat_id == c && a.msgs.first().is_some_and(|m| num(&m["id"]) == b) { let v = arr(&v["messages"]).to_vec(); a.earlier = v.len() >= 60; a.msgs.splice(0..0, v); a.fetch_pics(cx); }); }
    fn attach(&mut self, w: &mut Window, cx: &mut Context<Self>) { let r = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: None }); cx.spawn_in(w, async move |this, cx| { if let Ok(Ok(Some(p))) = r.await { this.update_in(cx, |a, w, cx| a.pick_files(p, w, cx)).ok(); } }).detach(); }
    fn pick_files(&mut self, p: Vec<PathBuf>, w: &mut Window, cx: &mut Context<Self>) {
        let most = self.me["most"].as_u64().unwrap_or(200 << 20); for f in p { let n = f.file_name().unwrap_or_default().to_string_lossy().into_owned(); match std::fs::metadata(&f) { Ok(m) if m.is_dir() => w.push_notification(Notification::error(format!("{n} is a folder. Pick the files in it.")), cx), Ok(m) if m.len() > most => w.push_notification(Notification::error(format!("{n} is too big. Files can be up to {} MB.", most >> 20)), cx), Ok(_) => if !self.files.contains(&f) { self.files.push(f) }, Err(e) => w.push_notification(Notification::error(format!("{n} couldn't be read: {e}")), cx) } } cx.notify();
    }
    fn send(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let text = self.say.read(cx).value().trim().to_string(); let Some(s) = self.srv.clone() else { return }; if self.sending || self.chat_id == 0 || (text.is_empty() && self.files.is_empty()) { return; } self.sending = true; cx.notify(); let (files, c, token) = (self.files.clone(), self.chat_id, s.token().to_string());
        cx.spawn_in(w, async move |this, cx| {
            let r = cx.background_executor().spawn(async move { let mut ids = vec![]; for f in &files { ids.push(s.upload(f)?); } s.ask("POST", &format!("chats/{c}"), Some(&json!({ "text": text, "files": ids }))) }).await;
            this.update_in(cx, |a, w, cx| { if a.srv.as_ref().is_none_or(|s| s.token() != token) { return; } a.sending = false; match r { Ok(_) => { if a.chat_id == c { a.files.clear(); a.say.update(cx, |s, cx| s.set_value("", w, cx)); a.load(CHAT | CHATS, w, cx); } } Err(f) => w.push_notification(Notification::error(format!("It didn't send. {}", f.words())), cx) } cx.notify(); }).ok();
        }).detach();
    }
    fn fetch_pics(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.srv.clone() else { return }; let want: Vec<String> = self.msgs.iter().flat_map(|m| arr(&m["files"])).filter(|f| f["width"].is_number()).map(|f| txt(&f["id"]).to_string()).filter(|i| !self.pics.contains_key(i)).collect(); for i in &want { self.pics.insert(i.clone(), None); }
        for i in want { let (s, j) = (s.clone(), i.clone()); cx.spawn(async move |this, cx| { let p = cx.background_executor().spawn(async move { s.bytes(&format!("files/{i}/small"), 20 << 20).ok().and_then(|b| picture(&b)) }).await; this.update(cx, |a, cx| { if p.is_some() { a.pics.insert(j, p); a.chat_end.scroll_to_bottom(); cx.notify(); } }).ok(); }).detach(); }
    }
    fn show_big(&mut self, id: String, name: String, cx: &mut Context<Self>) {
        let whole = format!("{id}!"); self.big = Some((id.clone(), name)); cx.notify(); if self.pics.contains_key(&whole) { return; } let Some(s) = self.srv.clone() else { return };
        cx.spawn(async move |this, cx| { let p = cx.background_executor().spawn(async move { s.bytes(&format!("files/{id}"), 60 << 20).ok().and_then(|b| picture(&b)) }).await; this.update(cx, |a, cx| { if p.is_some() { a.pics.retain(|k, _| !k.ends_with('!')); a.pics.insert(whole, p); cx.notify(); } }).ok(); }).detach();
    }
    fn save_file(&mut self, id: String, name: String, w: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.srv.clone() else { return }; let dir = std::env::var_os("USERPROFILE").map(|p| PathBuf::from(p).join("Downloads")).filter(|p| p.is_dir()).unwrap_or_else(std::env::temp_dir);
        cx.spawn_in(w, async move |this, cx| { let r = cx.background_executor().spawn(async move { s.save(&id, &name, &dir) }).await; this.update_in(cx, |_, w, cx| match r { Ok(p) => { let n = p.file_name().unwrap_or_default().to_string_lossy().into_owned(); w.push_notification(Notification::success(format!("Saved {n} in Downloads.")).action(move |_, _, _| { let p = p.clone(); Button::new("reveal").small().secondary().label("Show it").on_click(move |_, _, _| shell::reveal(&p)) }).timeout(Some(Duration::from_secs(8))), cx) } Err(f) => w.push_notification(Notification::error(f.words()), cx) }).ok(); }).detach();
    }

    // The sheet for one thing.
    /// Puts what the server says into the boxes, leaving alone the one being typed in.
    fn fill(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let i = self.detail["item"].clone(); let cols = arr(&self.columns(num(&i["board"]))).to_vec(); let due = day(txt(&i["vals"]["due"]));
        let value = |c: &Value| -> String { let v = &i["vals"][txt(&c["id"])]; match v { Value::String(s) => s.clone(), Value::Number(n) => n.to_string(), _ => String::new() } }; let typed: Vec<&Value> = cols.iter().filter(|c| matches!(txt(&c["kind"]), "text" | "link" | "number" | "money")).collect();
        if self.sheet.is_none() {
            let name = cx.new(|cx| InputState::new(w, cx).default_value(txt(&i["name"]).to_string())); let step = cx.new(|cx| InputState::new(w, cx).placeholder("Add a step")); let comment = cx.new(|cx| InputState::new(w, cx).placeholder("Write a comment")); let date = cx.new(|cx| { let mut d = DatePickerState::new(w, cx).date_formatter(|d| long_day(d.start().map_or_else(Date::default, |d| d.date()))); d.set_date(due.unwrap_or_default(), w, cx); d });
            if due.is_none() { date.update(cx, |d, cx| d.set_date(gpui_kit::component::calendar::Date::Single(None), w, cx)); }
            let mut subs = vec![cx.subscribe_in(&name, w, |a: &mut Self, _, e: &InputEvent, w, cx| if let InputEvent::PressEnter { .. } | InputEvent::Blur = e { a.commit(w, cx) })];
            subs.push(cx.subscribe_in(&date, w, |a: &mut Self, _, DatePickerEvent::Change(d): &DatePickerEvent, w, cx| { let d = d.start().map(|d| d.date()); a.set_due(d, w, cx); }));
            subs.push(cx.subscribe_in(&step, w, |a: &mut Self, s, e: &InputEvent, w, cx| if let InputEvent::PressEnter { .. } = e { let t = s.read(cx).value().trim().to_string(); if t.is_empty() { return; } s.update(cx, |s, cx| s.set_value("", w, cx)); let mut v = arr(&a.detail["item"]["steps"]).to_vec(); v.push(json!({ "text": t, "done": false })); a.steps(v, w, cx); }));
            subs.push(cx.subscribe_in(&comment, w, |a: &mut Self, s, e: &InputEvent, w, cx| if let InputEvent::PressEnter { .. } = e { let t = s.read(cx).value().trim().to_string(); if t.is_empty() { return; } let (s, id) = (s.clone(), a.item_id); a.act("POST", format!("items/{id}/comments"), json!({ "text": t }), w, cx, move |a, r, w, cx| if r.is_ok() { s.update(cx, |s, cx| s.set_value("", w, cx)); a.load(ITEM | BOARD | HOME, w, cx); }); }));
            let cells: Vec<_> = typed.iter().map(|c| { let e = cx.new(|cx| InputState::new(w, cx).default_value(value(c))); subs.push(cx.subscribe_in(&e, w, |a: &mut Self, _, e: &InputEvent, w, cx| if let InputEvent::PressEnter { .. } | InputEvent::Blur = e { a.commit(w, cx) })); (txt(&c["id"]).to_string(), txt(&c["kind"]).to_string(), e) }).collect();
            self.sheet = Some(Sheet { name, date, step, comment, cells, _subs: subs }); return;
        }
        let s = self.sheet.as_ref().unwrap(); let mut boxes = vec![(s.name.clone(), txt(&i["name"]).to_string())]; for c in typed { if let Some(x) = s.cells.iter().find(|x| x.0 == txt(&c["id"])) { boxes.push((x.2.clone(), value(c))); } }
        for (e, v) in boxes { if !e.read(cx).focus_handle(cx).is_focused(w) && e.read(cx).value() != v.as_str() { e.update(cx, |s, cx| s.set_value(v, w, cx)); } } let want = gpui_kit::component::calendar::Date::Single(due); if s.date.read(cx).date() != want { s.date.clone().update(cx, |d, cx| d.set_date(want, w, cx)); }
    }
    /// Sends whatever has been typed and changed.
    fn commit(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let (Some(s), true) = (&self.sheet, self.item_id != 0 && self.detail.is_object() && !self.kid()) else { return }; let i = &self.detail["item"]; let mut body = json!({}); let mut wrong = None;
        let n = s.name.read(cx).value().trim().to_string(); if !n.is_empty() && n != txt(&i["name"]) { body["name"] = json!(n); }
        for (id, kind, e) in &s.cells {
            let t = e.read(cx).value().trim().to_string(); let had = &i["vals"][id]; let new = if t.is_empty() { Value::Null } else if kind == "number" || kind == "money" { match t.replace(['$', ',', ' '], "").parse::<f64>() { Ok(n) if n.is_finite() => json!(n), _ => { wrong = Some((e.clone(), had.clone(), t)); continue; } } } else { json!(t) };
            if new != *had && new.as_f64().is_none_or(|n| had.as_f64() != Some(n)) { body["vals"][id] = new; }
        }
        if let Some((e, had, t)) = wrong { let back = if had.is_null() { String::new() } else { had.to_string() }; e.update(cx, |s, cx| s.set_value(back, w, cx)); w.push_notification(Notification::error(format!("\"{t}\" isn't a number.")), cx); }
        if body.as_object().is_some_and(|o| !o.is_empty()) { let id = self.item_id; if let Some(o) = body["vals"].as_object() { for (k, v) in o { self.detail["item"]["vals"][k] = v.clone(); } } if body["name"].is_string() { self.detail["item"]["name"] = body["name"].clone(); } if body["vals"].is_null() { body.as_object_mut().unwrap().remove("vals"); } self.put(id, body, w, cx); }
    }
    fn set(&mut self, col: &str, v: Value, w: &mut Window, cx: &mut Context<Self>) { let id = self.item_id; self.detail["item"]["vals"][col] = v.clone(); let mut b = json!({ "vals": {} }); b["vals"][col] = v; self.put(id, b, w, cx); cx.notify(); }
    /// A new day keeps the time that was set.
    fn set_due(&mut self, d: Option<Date>, w: &mut Window, cx: &mut Context<Self>) { let had = txt(&self.detail["item"]["vals"]["due"]).to_string(); if day(&had) == d { return; } let v = d.map_or(Value::Null, |d| json!(format!("{d}{}", had.get(10..).unwrap_or("")))); self.set("due", v, w, cx); }
    fn steps(&mut self, v: Vec<Value>, w: &mut Window, cx: &mut Context<Self>) { let id = self.item_id; self.detail["item"]["steps"] = json!(v); self.put(id, json!({ "steps": v }), w, cx); cx.notify(); }
    fn bin(&mut self, w: &mut Window, cx: &mut Context<Self>) { let id = self.item_id; let name = txt(&self.detail["item"]["name"]).to_string(); self.act("POST", format!("items/{id}/remove"), json!({}), w, cx, move |a, r, w, cx| if let Ok(v) = r { if a.item_id == id { a.shut(); a.focus.focus(w, cx); } a.undoable(format!("{name} is in the bin."), num(&v["undo"]), w, cx); a.load(HOME | BOARD | ME, w, cx); }); }

    // Looking things up.
    fn today(&self) -> Date { day(txt(&self.me["today"])).unwrap_or_else(|| jiff::ZonedDateTime::now().date()) }
    fn day_in(&self, s: &str) -> String { let t = day_word(s, self.today(), self.h24); for w in ["Today", "Tomorrow", "Yesterday"] { if t.starts_with(w) { return t.replacen(w, &w.to_lowercase(), 1); } } t }
    fn person(&self, id: i64) -> Option<&Value> { arr(&self.me["people"]).iter().find(|p| num(&p["id"]) == id) }
    fn name(&self, id: i64) -> Option<String> { self.person(id).map(|p| txt(&p["name"]).into()) }
    fn kid(&self) -> bool { matches!(txt(&self.me["me"]["role"]), "kid" | "screen") }
    fn columns(&self, board: i64) -> Value { if num(&self.board["board"]["id"]) == board { return self.board["board"]["columns"].clone(); } arr(&self.me["boards"]).iter().find(|b| num(&b["id"]) == board).map_or(Value::Null, |b| b["columns"].clone()) }
    fn faces(&self, v: &Value) -> impl IntoElement + use<> { h_flex().flex_shrink_0().min_w(px(26.)).justify_center().children(arr(v).iter().filter_map(|i| self.person(num(i))).take(4).enumerate().map(|(n, p)| face(p, 26.).when(n > 0, |d| d.ml(px(-7.))))) }
    fn web(&self, to: &str, cx: &mut App) { if let Some(s) = &self.srv { cx.open_url(&board_link(&s.base, to)); } }

    // Drawing.
    fn tick_box(&self, item: &Value, place: &str, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let on = self.is_done(item); let i = item.clone(); let label = format!("{} {}", if on { "Not done:" } else { "Done:" }, txt(&item["name"]));
        div().id(SharedString::from(format!("{place}-{}", num(&item["id"])))).role(Role::CheckBox).aria_label(label).aria_toggled(if on { Toggled::True } else { Toggled::False }).test_support().size(px(34.)).flex_shrink_0().flex().items_center().justify_center().cursor_pointer().group("tick").on_click(cx.listener(move |a, _, w, cx| a.finish(&i, w, cx)))
            .child(div().size(px(22.)).rounded_full().flex().items_center().justify_center().map(|d| if on { d.bg(hue(NEW, 1.)).shadow(glow(NEW, 0.5)).child(Icon::new(IconName::Check).size(px(14.)).text_color(rgb(0x06170f))) } else { d.border_2().border_color(sheen(0.35)).group_hover("tick", |s| s.border_color(hue(NEW, 1.))) }))
    }
    /// The small signs after a name: comes round again, steps, comments, files.
    fn signs(&self, i: &Value) -> impl IntoElement + use<> {
        let bit = |icon: IconName, n: i64| h_flex().gap(px(3.)).text_size(px(12.)).text_color(hue(FAINT, 1.)).child(Icon::new(icon).size(px(13.))).when(n > 0, |d| d.child(n.to_string())); let s = arr(&i["steps"]);
        h_flex().gap(px(9.)).flex_shrink_0().when(i["repeat"].is_object(), |d| d.child(bit(IconName::Repeat, 0))).when(!s.is_empty(), |d| d.child(div().text_size(px(12.)).text_color(hue(FAINT, 1.)).child(format!("{}/{}", s.iter().filter(|s| s["done"] == true).count(), s.len())))).when(num(&i["comments"]) > 0, |d| d.child(bit(IconName::MessageCircle, num(&i["comments"])))).when(num(&i["files"]) > 0, |d| d.child(bit(IconName::Paperclip, num(&i["files"]))))
    }
    fn due_row(&self, x: &Value, first: bool, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let i = &x["item"]; let id = num(&i["id"]); let on = self.is_done(i); let late = num(&x["days"]) < 0;
        h_flex().w_full().min_h(px(48.)).py(px(4.)).gap(px(8.)).when(!first, |d| d.border_t_1().border_color(sheen(0.055))).child(self.tick_box(i, "do", cx))
            .child(v_flex().id(SharedString::from(format!("open-{id}"))).role(Role::Button).aria_label(txt(&i["name"]).to_string()).test_support().flex_1().min_w_0().cursor_pointer().hover(|s| s.text_color(hue(0x7cc4ff, 1.))).on_click(cx.listener(move |a, _, w, cx| a.open(id, w, cx)))
                .child(div().w_full().truncate().when(on, |d| d.line_through().text_color(hue(FAINT, 1.))).child(txt(&i["name"]).to_string())).child(h_flex().gap(px(8.)).text_size(px(12.5)).child(div().text_color(hue(pale(color(&x["color"])), 1.)).child(txt(&x["board"]).to_string())).when(i["last_done"].is_array(), |d| d.child(div().text_color(hue(FAINT, 1.)).child(format!("last done {}", ago(num(&i["last_done"][0]), now() / 1000)))))))
            .child(self.signs(i)).child(div().flex_shrink_0().text_size(px(12.5)).text_color(hue(if late { EMBER } else { MUTED }, 1.)).child(day_word(txt(&x["due"]), self.today(), self.h24))).child(self.faces(&i["vals"]["who"]))
    }
    fn today_page(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.home.is_null() || self.me.is_null() { return self.waiting(); } let today = self.today(); let whose = self.whose; let mine = |x: &&Value| { let w = arr(&x["item"]["vals"]["who"]); whose == 0 || (whose == -1 && w.is_empty()) || w.iter().any(|p| num(p) == whose) };
        let list: Vec<&Value> = arr(&self.home["due"]).iter().filter(mine).collect(); let open: Vec<_> = list.iter().filter(|x| !self.is_done(&x["item"])).collect(); let late = open.iter().filter(|x| num(&x["days"]) < 0).count(); let n = open.iter().filter(|x| num(&x["days"]) == 0).count();
        let hour = jiff::ZonedDateTime::now().hour(); let hello = format!("{}, {}. {}", if hour < 12 { "Good morning" } else if hour < 18 { "Good afternoon" } else { "Good evening" }, txt(&self.me["me"]["name"]), if n > 0 { format!("{} for today{}.", plural(n, "thing"), if late > 0 { format!(", and {late} late") } else { String::new() }) } else if late > 0 { format!("Nothing new today, but {} {} late.", plural(late, "thing"), if late == 1 { "is" } else { "are" }) } else { "Nothing left for today.".into() });
        let people: Vec<&Value> = arr(&self.me["people"]).iter().filter(|p| p["active"] == true).collect(); let pick = |id: i64, l: String, cx: &mut Context<Self>| chip(SharedString::from(format!("whose{id}")), l, whose == id, VOLT, "Show only these", cx.listener(move |a, _, _, cx| { a.whose = id; cx.notify(); })).into_any_element(); let mut chips = vec![pick(0, "Everyone".into(), cx)]; if people.len() > 1 { for p in &people { let id = num(&p["id"]); chips.push(pick(id, if id == num(&self.me["me"]["id"]) { "Me".into() } else { txt(&p["name"]).into() }, cx)); } chips.push(pick(-1, "Nobody yet".into(), cx)); }
        let top = pane().flex().flex_wrap().items_center().gap(px(16.)).child(v_flex().flex_1().min_w(px(280.)).child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(hello)).child(quiet(long_day(today)))).children(self.weather()).child(h_flex().gap(px(7.)).flex_wrap().max_w(px(440.)).justify_end().children(chips));
        type Part = (&'static str, fn(i64) -> bool); let parts: [Part; 5] = [("Late", |d| d < 0), ("Today", |d| d == 0), ("Tomorrow", |d| d == 1), ("This week", |d| d > 1 && d < 7), ("Later", |d| d >= 7)]; let mut left = v_flex().flex_1().min_w_0().gap(px(10.)); let none = list.is_empty();
        for (t, f) in parts { let v: Vec<_> = list.iter().filter(|x| f(num(&x["days"]))).take(60).collect(); if v.is_empty() { continue; } let l = t == "Late"; left = left.child(pane().child(h_flex().mb(px(4.)).gap(px(10.)).when(l, |d| d.child(dot(EMBER))).child(title(t).when(l, |d| d.text_color(hue(EMBER, 1.)))).child(quiet(v.len().to_string()).text_color(hue(FAINT, 1.)))).children(v.iter().enumerate().map(|(k, x)| self.due_row(x, k == 0, cx)))); }
        if none { left = left.child(pane().py(px(44.)).flex().flex_col().items_center().gap(px(16.)).child(quiet(if arr(&self.me["boards"]).is_empty() { "There are no boards yet. Make the first one in the browser." } else if whose != 0 { "Nothing here for them in the next five weeks." } else { "Nothing due in the next five weeks. Give something on a board a date and it shows up here." })).when(arr(&self.me["boards"]).is_empty() && !self.kid(), |d| d.child(Button::new("first").primary().label("Open in the browser").on_click(cx.listener(|a, _, _, cx| a.web("boards", cx)))))); }
        v_flex().w_full().gap(px(10.)).child(top).child(h_flex().w_full().items_start().gap(px(10.)).child(left).when(self.item_id == 0, |d| d.child(self.beside(cx)))).into_any_element()
    }
    fn weather(&self) -> Option<impl IntoElement + use<>> {
        let n = &self.sky["now"]; if !n.is_object() { return None; } let (k, word) = words::sky(num(&n["code"])); let night = n["day"] == false; let i = match k { Sky::Sun if night => IconName::Moon, Sky::Sun => IconName::Sun, Sky::Part if night => IconName::Cloud, Sky::Part => IconName::CloudSun, Sky::Cloud => IconName::Cloud, Sky::Fog => IconName::CloudFog, Sky::Rain => IconName::CloudRain, Sky::Snow => IconName::CloudSnow, Sky::Storm => IconName::CloudLightning };
        let d = &self.sky["days"][0]; Some(h_flex().gap(px(10.)).flex_shrink_0().child(Icon::new(i).size(px(28.)).text_color(hue(pale(VOLT), 1.))).child(v_flex().child(div().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(degrees(&n["temp"]))).child(quiet(format!("{word}, {} to {}", degrees(&d["low"]), degrees(&d["high"]))))))
    }
    /// The narrow column on Today: dinner, dates, what's on, what got done.
    fn beside(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let today = self.today(); let day_s = today.to_string(); let mut c = v_flex().w(px(300.)).flex_shrink_0().gap(px(10.));
        if let Some(m) = arr(&self.home["meals"]).iter().find(|m| m["day"] == day_s.as_str() && m["slot"] == "dinner") { let mut l = vec![]; if let Some(p) = self.name(num(&m["cook"])) { l.push(format!("{p} is cooking")); } if num(&m["minutes"]) > 0 { l.push(format!("{} min", num(&m["minutes"]))); } c = c.child(pane().child(h_flex().gap(px(12.)).child(Icon::new(IconName::Utensils).size(px(18.)).text_color(hue(pale(EMBER), 1.))).child(v_flex().min_w_0().flex_1().child(quiet("Dinner tonight")).child(div().font_weight(FontWeight::SEMIBOLD).child(txt(&m["name"]).to_string())).when(!l.is_empty(), |d| d.child(quiet(l.join(", "))))))); }
        let dates = arr(&self.home["dates"]); if !dates.is_empty() { c = c.child(pane().flex().flex_col().gap(px(8.)).child(title("Dates to know")).children(dates.iter().take(8).map(|d| { let id = num(&d["item"]); h_flex().id(SharedString::from(format!("date-{id}-{}", txt(&d["column_id"])))).gap(px(10.)).cursor_pointer().hover(|s| s.text_color(hue(0x7cc4ff, 1.))).on_click(cx.listener(move |a, _, w, cx| a.open(id, w, cx))).child(dot(color(&d["color"]))).child(v_flex().flex_1().min_w_0().child(div().w_full().truncate().child(txt(&d["name"]).to_string())).child(quiet(txt(&d["column"]).to_string()))).child(quiet(day_word(txt(&d["day"]), today, self.h24)).flex_shrink_0().when(num(&d["days"]) < 0, |d| d.text_color(hue(EMBER, 1.)))) }))); }
        let on = |e: &&Value| { let (s, n) = (day(txt(&e["start"])), day(txt(&e["end"]))); s.is_some_and(|s| s <= today) && if e["all_day"] == true { n.is_none_or(|n| n > today) || s == Some(today) } else { n.is_none_or(|n| n >= today) } }; let (a, b): (Vec<&Value>, Vec<&Value>) = arr(&self.home["events"]).iter().partition(on);
        let line = |e: &Value, dated: bool| { let time = if e["all_day"] == true { "All day".to_string() } else { [clock(txt(&e["start"]), self.h24), clock(txt(&e["end"]), self.h24)].into_iter().flatten().collect::<Vec<_>>().join(" to ") }; let place = txt(&e["place"]); let mut l = if dated { format!("{}, {}", day_word(txt(&e["start"]).get(..10).unwrap_or(""), today, self.h24), if time == "All day" { "all day".into() } else { time }) } else { time }; if !place.is_empty() { l = format!("{l}, {place}"); } h_flex().gap(px(10.)).child(dot(color(&e["color"]))).child(v_flex().flex_1().min_w_0().child(txt(&e["title"]).to_string()).child(quiet(l))) };
        if !a.is_empty() || !b.is_empty() { c = c.child(pane().flex().flex_col().gap(px(9.)).when(!a.is_empty(), |d| d.child(title("On today")).children(a.iter().map(|e| line(e, false)))).when(!b.is_empty(), |d| d.child(title("Coming up").when(!a.is_empty(), |d| d.mt(px(6.)))).children(b.iter().take(6).map(|e| line(e, true))))); }
        let done = arr(&self.home["done"]); let mut tally: Vec<(&Value, usize)> = arr(&self.me["people"]).iter().map(|p| (p, done.iter().filter(|d| d["person"] == p["id"]).count())).filter(|x| x.1 > 0).collect(); tally.sort_by_key(|x| std::cmp::Reverse(x.1));
        c.child(pane().flex().flex_col().gap(px(8.)).child(title("Done this week")).when(done.is_empty(), |d| d.child(quiet("Nothing yet."))).children(tally.iter().map(|(p, n)| h_flex().gap(px(10.)).child(face(p, 26.)).child(div().flex_1().truncate().child(txt(&p["name"]).to_string())).child(div().font_family(MONO).text_size(px(12.)).child(n.to_string())))).child(v_flex().children({ let v: Vec<_> = done.iter().take(7).collect(); let n = v.len(); v.into_iter().enumerate().map(move |(k, d)| h_flex().h(px(30.)).gap(px(8.)).text_size(px(12.5)).child(twig(NEW, if k + 1 == n { Twig::Last } else { Twig::Middle }, 30.)).child(div().flex_1().min_w_0().truncate().child(txt(&d["name"]).to_string())).child(div().flex_shrink_0().text_color(hue(FAINT, 1.)).child(ago(num(&d["at"]), now() / 1000)))).collect::<Vec<_>>() })))
    }
    fn waiting(&self) -> AnyElement { pane().py(px(60.)).flex().flex_col().items_center().gap(px(18.)).child(mark(Rune::Berkano, 56.)).child(match &self.line { Line::Gone(m) => quiet(format!("{m} Trying again.")).text_color(hue(EMBER, 1.)), _ => quiet("Opening your home") }).into_any_element() }
    fn boards_page(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.me.is_null() { return self.waiting(); } if self.board_id != 0 { return self.board_page(cx); }
        let tiles: Vec<_> = arr(&self.me["boards"]).iter().filter(|b| b["archived"] != true).map(|b| { let (id, c, n) = (num(&b["id"]), color(&b["color"]), &b["count"]); let (open, late) = (num(&n["open"]), num(&n["late"]));
            glass().id(SharedString::from(format!("board-{id}"))).role(Role::Button).aria_label(txt(&b["name"]).to_string()).test_support().relative().w(px(272.)).min_h(px(96.)).p(px(16.)).pl(px(22.)).cursor_pointer().hover(|s| s.border_color(hue(c, 0.6))).on_click(cx.listener(move |a, _, w, cx| a.open_board(id, w, cx)))
                .child(div().absolute().left_0().top(px(14.)).bottom(px(14.)).w(px(4.)).rounded_full().bg(hue(c, 1.)).shadow(glow(c, 0.7))).child(title(txt(&b["name"]).to_string())).when(!txt(&b["about"]).is_empty(), |d| d.child(quiet(txt(&b["about"]).to_string()))).child(h_flex().mt(px(10.)).gap(px(8.)).child(quiet(if open == 0 { "Nothing to do".to_string() } else { format!("{open} to do") })).when(late > 0, |d| d.child(tag(format!("{late} late"), EMBER))).when(txt(&b["share"]) == "me", |d| d.child(tag("Only you", 0x8b97ad))).when(txt(&b["share"]) == "adults", |d| d.child(tag("Grown-ups", 0x8b97ad)))) }).collect();
        v_flex().w_full().gap(px(12.)).child(h_flex().w_full().px(px(4.)).child(title("Boards")).child(div().flex_1()).when(!self.kid(), |d| d.child(Button::new("new-board").small().ghost().icon(IconName::ExternalLink).label("Make a board in the browser").on_click(cx.listener(|a, _, _, cx| a.web("boards", cx)))))).when(tiles.is_empty(), |d| d.child(pane().child(quiet("There are no boards yet.")))).child(h_flex().w_full().items_stretch().gap(px(10.)).flex_wrap().children(tiles)).into_any_element()
    }
    fn board_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let known = arr(&self.me["boards"]).iter().find(|b| num(&b["id"]) == self.board_id).cloned().unwrap_or(Value::Null); let id = self.board_id; let b = if self.board.is_null() { &known } else { &self.board["board"] }; let items = arr(&self.board["items"]); let done = items.iter().filter(|i| self.is_done(i)).count();
        // With a sheet open there's room for the columns that matter most.
        let cols: Vec<&Value> = arr(&b["columns"]).iter().filter(|c| self.item_id == 0 || matches!(txt(&c["id"]), "who" | "due" | "status")).take(7).collect();
        let head = h_flex().w_full().gap(px(10.)).px(px(4.)).child(Button::new("all-boards").small().ghost().icon(IconName::ChevronLeft).label("Boards").on_click(cx.listener(|a, _, _, cx| { a.board_id = 0; a.board = Value::Null; cx.notify(); }))).child(dot(color(&b["color"]))).child(title(txt(&b["name"]).to_string())).child(div().flex_1()).when(done > 0, |d| d.child(chip("done-too", format!("{done} done"), self.done_too, NEW, "Show what's finished", cx.listener(|a, _, _, cx| { a.done_too = !a.done_too; cx.notify(); })))).child(Button::new("board-web").small().ghost().icon(IconName::ExternalLink).label("Open in the browser").on_click(cx.listener(move |a, _, _, cx| a.web(&format!("board-{id}"), cx))));
        let groups: Vec<_> = arr(&b["groups"]).iter().map(|g| { let (gid, c) = (txt(&g["id"]).to_string(), color(&g["color"])); let v: Vec<&Value> = items.iter().filter(|i| i["group"] == g["id"] && (self.done_too || !self.is_done(i) || self.ticked.contains_key(&num(&i["id"])))).collect(); let adding = self.add_to.as_deref() == Some(&gid);
            let sums: Vec<_> = cols.iter().map(|c| if v.len() > 1 && matches!(txt(&c["kind"]), "money" | "number") { let n: Vec<f64> = v.iter().filter_map(|i| i["vals"][txt(&c["id"])].as_f64()).collect(); if n.is_empty() { String::new() } else { money(n.iter().sum()) } } else { String::new() }).collect();
            pane().relative().p(px(0.)).py(px(12.)).pl(px(16.)).pr(px(12.)).child(div().absolute().left_0().top(px(14.)).bottom(px(14.)).w(px(4.)).rounded_full().bg(hue(c, 1.)).shadow(glow(c, 0.6)))
                .child(h_flex().w_full().h(px(30.)).child(h_flex().flex_1().min_w_0().gap(px(9.)).pl(px(8.)).child(title(txt(&g["name"]).to_string()).text_color(hue(pale(c), 1.))).child(quiet(v.len().to_string()).text_color(hue(FAINT, 1.)))).when(!v.is_empty(), |d| d.children(cols.iter().map(|c| quiet(txt(&c["name"]).to_string()).w(px(wide(c))).flex_shrink_0().text_center().truncate()))))
                .children(v.iter().map(|i| self.board_row(i, &cols, cx))).when(sums.iter().any(|s| !s.is_empty()), |d| d.child(h_flex().w_full().h(px(30.)).border_t_1().border_color(sheen(0.12)).child(div().flex_1()).children(cols.iter().zip(&sums).map(|(c, s)| div().w(px(wide(c))).flex_shrink_0().text_center().font_family(MONO).text_size(px(12.)).child(s.clone())))))
                .when(!self.kid(), |d| d.child(if adding { h_flex().h(px(38.)).px(px(4.)).child(Input::new(&self.add).aria_label("Add something")).into_any_element() } else { let g2 = gid.clone(); h_flex().id(SharedString::from(format!("add-{gid}"))).role(Role::Button).aria_label(format!("Add to {}", txt(&g["name"]))).test_support().h(px(38.)).px(px(10.)).gap(px(12.)).cursor_pointer().text_color(hue(FAINT, 1.)).hover(|s| s.text_color(hue(TEXT, 1.))).child(Icon::new(IconName::Plus).size(px(15.))).child("Add something").on_click(cx.listener(move |a, _, w, cx| { a.add_to = Some(g2.clone()); a.add.update(cx, |s, cx| { s.set_value("", w, cx); s.focus(w, cx); }); cx.notify(); })).into_any_element() })) }).collect();
        v_flex().w_full().gap(px(10.)).child(head).when(self.board.is_null(), |d| d.child(self.waiting())).children(groups).into_any_element()
    }
    fn board_row(&self, i: &Value, cols: &[&Value], cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let id = num(&i["id"]); let on = self.is_done(i); let cells: Vec<_> = cols.iter().map(|c| div().w(px(wide(c))).flex_shrink_0().px(px(3.)).flex().items_center().justify_center().text_size(px(13.)).child(self.cell(i, c, cx))).collect();
        h_flex().w_full().min_h(px(40.)).border_t_1().border_color(sheen(0.06)).when(self.item_id == id, |d| d.bg(hue(VOLT, 0.10))).child(self.tick_box(i, "row", cx)).child(h_flex().id(SharedString::from(format!("item-{id}"))).role(Role::Button).aria_label(txt(&i["name"]).to_string()).test_support().flex_1().min_w_0().h(px(38.)).pl(px(6.)).gap(px(10.)).cursor_pointer().hover(|s| s.text_color(hue(0x7cc4ff, 1.))).on_click(cx.listener(move |a, _, w, cx| a.open(id, w, cx))).child(div().min_w_0().truncate().when(on, |d| d.line_through().text_color(hue(FAINT, 1.))).child(txt(&i["name"]).to_string())).child(self.signs(i))).children(cells)
    }
    /// One value on a board. A status or a choice can be changed right there.
    fn cell(&self, i: &Value, c: &Value, cx: &mut Context<Self>) -> AnyElement {
        let (id, col) = (num(&i["id"]), txt(&c["id"]).to_string()); let v = &i["vals"][&col]; let kind = txt(&c["kind"]);
        if matches!(kind, "status" | "choice") {
            let o = arr(&c["options"]).iter().find(|o| o["id"] == *v); let n = o.map_or("", |o| txt(&o["name"])).to_string(); let k = o.map(|o| color(&o["color"])); if self.kid() { return div().truncate().child(n).into_any_element(); }
            let all: Vec<(String, String)> = arr(&c["options"]).iter().map(|o| (txt(&o["id"]).to_string(), txt(&o["name"]).to_string())).collect(); let (me, now_) = (cx.entity().downgrade(), txt(v).to_string());
            return h_flex().w_full().h(px(32.)).rounded(px(7.)).overflow_hidden().when_some(k, |d, k| d.bg(hue(k, 0.22)).text_color(hue(pale(k), 1.))).child(Button::new(SharedString::from(format!("{col}-{id}"))).ghost().w(px(wide(c) - 6.)).h(px(32.)).label(n).accessibility_label(txt(&c["name"]).to_string()).dropdown_menu(move |mut m, _, _| { for (o, n) in &all { let (me, o, col) = (me.clone(), o.clone(), col.clone()); m = m.item(PopupMenuItem::new(n.clone()).checked(o == now_).on_click(move |_, w, cx| { let mut b = json!({ "vals": {} }); b["vals"][&col] = json!(o); me.update(cx, |a, cx| a.put(id, b, w, cx)).ok(); })); } m })).into_any_element();
        }
        match kind { "people" => self.faces(v).into_any_element(), "date" => { let late = col == "due" && !self.is_done(i) && day(txt(v)).is_some_and(|d| d < self.today()); div().truncate().when(late, |d| d.text_color(hue(EMBER, 1.))).child(if v.is_null() { String::new() } else { day_word(txt(v), self.today(), self.h24) }).into_any_element() } "money" | "number" => div().font_family(MONO).text_size(px(12.)).child(v.as_f64().map_or(String::new(), money)).into_any_element(), "check" => div().when(*v == true, |d| d.child(Icon::new(IconName::Check).size(px(15.)).text_color(hue(NEW, 1.)))).into_any_element(), "link" => div().truncate().text_color(hue(pale(VOLT), 1.)).child(txt(v).trim_start_matches("https://").trim_start_matches("http://").trim_start_matches("www.").split('/').next().unwrap_or("").to_string()).into_any_element(), _ => div().truncate().child(txt(v).lines().next().unwrap_or("").to_string()).into_any_element() }
    }
    fn sheet_pane(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if self.item_id == 0 { return None; } let close = Button::new("close-sheet").small().ghost().icon(IconName::X).accessibility_label("Close").on_click(cx.listener(|a, _, w, cx| a.close_sheet(w, cx))); let shell_ = glass().w(px(400.)).h_full().flex_shrink_0().overflow_hidden();
        let (Some(s), true) = (&self.sheet, self.detail.is_object()) else { return Some(shell_.p(px(18.)).child(h_flex().child(quiet("Opening it")).child(div().flex_1()).child(close)).into_any_element()) };
        let i = &self.detail["item"]; let (id, bid, kid) = (num(&i["id"]), num(&i["board"]), self.kid()); let board = arr(&self.me["boards"]).iter().find(|b| num(&b["id"]) == bid); let cols = self.columns(bid); let today = self.today(); let line = |l: &str, k: AnyElement| v_flex().gap(px(6.)).child(quiet(l.to_string())).child(k);
        let mut v = v_flex().w_full().p(px(18.)).gap(px(16.)); v = v.child(h_flex().gap(px(8.)).when_some(board, |d, b| d.child(dot(color(&b["color"]))).child(quiet(txt(&b["name"]).to_string()))).child(div().flex_1()).child(Button::new("item-web").small().ghost().icon(IconName::ExternalLink).tooltip("Open in the browser, for repeats, files and links").accessibility_label("Open in the browser").on_click(cx.listener(move |a, _, _, cx| a.web(&format!("item-{id}"), cx)))).child(close));
        v = v.child(h_flex().gap(px(6.)).child(self.tick_box(i, "sheet", cx)).child(if kid { title(txt(&i["name"]).to_string()).into_any_element() } else { Input::new(&s.name).aria_label("Name").into_any_element() }));
        for c in arr(&cols) {
            let (col, name, kind) = (txt(&c["id"]).to_string(), txt(&c["name"]).to_string(), txt(&c["kind"])); let val = &i["vals"][&col]; if kid && val.is_null() { continue; }
            let body: AnyElement = if kid { h_flex().child(self.cell(i, c, cx)).into_any_element() } else { match kind {
                "people" => { let has: Vec<i64> = arr(val).iter().map(num).collect(); h_flex().gap(px(7.)).flex_wrap().children(arr(&self.me["people"]).iter().filter(|p| p["active"] == true || has.contains(&num(&p["id"]))).map(|p| { let (pid, on, col, mut new) = (num(&p["id"]), has.contains(&num(&p["id"])), col.clone(), has.clone()); if on { new.retain(|x| *x != pid) } else { new.push(pid) } chip(SharedString::from(format!("{col}-p{pid}")), txt(&p["name"]).to_string(), on, color(&p["color"]), "Give it to them, or take it off them", cx.listener(move |a, _, w, cx| a.set(&col, if new.is_empty() { Value::Null } else { json!(new) }, w, cx))) })).into_any_element() }
                "date" if col == "due" => { let d = day(txt(val)); let at = |l: &'static str, n: Option<i64>, cx: &mut Context<Self>| { let to = n.map(|n| today.checked_add(jiff::Span::new().days(n)).unwrap_or(today)); chip(SharedString::from(format!("due-{l}")), l, to.is_some() && to == d, VOLT, "Set when it's due", cx.listener(move |a, _, w, cx| a.set_due(to, w, cx))).into_any_element() }; v_flex().gap(px(8.)).child(h_flex().gap(px(7.)).child(at("Today", Some(0), cx)).child(at("Tomorrow", Some(1), cx)).child(at("In a week", Some(7), cx)).when(d.is_some(), |x| x.child(at("No date", None, cx)))).child(DatePicker::new(&s.date).placeholder("Another day").accessibility_label("Due")).when_some(clock(txt(val), self.h24), |x, t| x.child(quiet(format!("At {t}")))).into_any_element() }
                "date" => { let t = if val.is_null() { "Not set".to_string() } else { day_word(txt(val), today, self.h24) }; div().text_size(px(13.)).child(t).into_any_element() }
                "status" | "choice" => h_flex().gap(px(7.)).flex_wrap().children(arr(&c["options"]).iter().map(|o| { let on = o["id"] == *val; let (col, to) = (col.clone(), if on && kind == "choice" { Value::Null } else { o["id"].clone() }); chip(SharedString::from(format!("{col}-o{}", txt(&o["id"]))), txt(&o["name"]).to_string(), on, color(&o["color"]), "Choose this", cx.listener(move |a, _, w, cx| a.set(&col, to.clone(), w, cx))) })).into_any_element(),
                "check" => { let on = *val == true; let col = col.clone(); Switch::new(SharedString::from(format!("{col}-check"))).checked(on).accessibility_label(name.clone()).on_click(cx.listener(move |a, on: &bool, w, cx| a.set(&col, json!(*on), w, cx))).into_any_element() }
                _ => match s.cells.iter().find(|x| x.0 == col) { Some(x) => { let link = (kind == "link").then(|| txt(val).to_string()).filter(|l| l.starts_with("https://") || l.starts_with("http://")); h_flex().gap(px(6.)).child(div().flex_1().child(Input::new(&x.2).aria_label(name.clone()))).when_some(link, |d, l| d.child(Button::new(SharedString::from(format!("{col}-go"))).small().secondary().label("Open").on_click(move |_, _, cx| cx.open_url(&l)))).into_any_element() } None => continue },
            } }; v = v.child(line(&name, body));
        }
        if i["repeat"].is_object() { v = v.child(line("Comes round", div().text_size(px(13.)).child(repeat(&i["repeat"], |p| self.name(p))).into_any_element())); }
        let steps = arr(&i["steps"]).to_vec(); if !steps.is_empty() || !kid { let n = steps.len(); v = v.child(line("Steps", v_flex().children(steps.iter().enumerate().map(|(k, t)| { let on = t["done"] == true; let mut new = steps.clone(); new[k]["done"] = json!(!on); h_flex().id(("step", k)).role(Role::CheckBox).aria_label(txt(&t["text"]).to_string()).test_support().min_h(px(32.)).gap(px(8.)).cursor_pointer().on_click(cx.listener(move |a, _, w, cx| a.steps(new.clone(), w, cx))).child(twig(if on { NEW } else { VOLT }, if k + 1 == n { Twig::Last } else { Twig::Middle }, 32.)).child(div().flex_1().min_w_0().when(on, |d| d.line_through().text_color(hue(FAINT, 1.))).child(txt(&t["text"]).to_string())).when(on, |d| d.child(Icon::new(IconName::Check).size(px(14.)).text_color(hue(NEW, 1.)))) })).when(!kid, |d| d.child(div().mt(px(4.)).child(Input::new(&s.step).aria_label("Add a step")))).into_any_element())); }
        let files = arr(&self.detail["files"]); if !files.is_empty() { v = v.child(line("Files", h_flex().gap(px(7.)).flex_wrap().children(files.iter().enumerate().map(|(k, f)| { let (id, n) = (txt(&f["id"]).to_string(), txt(&f["name"]).to_string()); let n2 = n.clone(); Button::new(("item-file", k)).small().secondary().max_w(px(350.)).icon(IconName::Download).label(n).tooltip("Save it in Downloads").on_click(cx.listener(move |a, _, w, cx| a.save_file(id.clone(), n2.clone(), w, cx))) })).into_any_element())); }
        v = v.child(line("Comments", v_flex().gap(px(9.)).children(arr(&self.detail["comments"]).iter().map(|c| { let p = self.person(num(&c["person"])); h_flex().items_start().gap(px(9.)).when_some(p, |d, p| d.child(face(p, 24.))).child(v_flex().flex_1().min_w_0().child(txt(&c["text"]).to_string()).child(quiet(ago(num(&c["at"]), now() / 1000)).text_color(hue(FAINT, 1.)))) })).child(Input::new(&s.comment).aria_label("Write a comment")).into_any_element()));
        if !kid { v = v.child(h_flex().child(Button::new("bin").small().ghost().icon(IconName::Trash).label("Put it in the bin").on_click(cx.listener(|a, _, w, cx| a.bin(w, cx))))); }
        Some(shell_.child(div().size_full().overflow_y_scrollbar().child(v)).into_any_element())
    }
    fn chat_name(&self, c: &Value) -> String { if c["home"] == true { return "Home".into(); } if !txt(&c["name"]).is_empty() { return txt(&c["name"]).into(); } let me = num(&self.me["me"]["id"]); let v: Vec<_> = arr(&c["people"]).iter().filter(|p| num(p) != me).filter_map(|p| self.name(num(p))).collect(); if v.is_empty() { "Just you".into() } else { v.join(", ") } }
    fn chat_page(&self, cx: &mut Context<Self>) -> AnyElement {
        if self.chats.is_null() || self.me.is_null() { return self.waiting(); } let me = num(&self.me["me"]["id"]); let t = now() / 1000; let chats = arr(&self.chats);
        let rows: Vec<_> = chats.iter().map(|c| { let (id, on, un) = (num(&c["id"]), num(&c["id"]) == self.chat_id, num(&c["unread"])); let l = &c["last"]; let what = if !txt(&l["text"]).is_empty() { txt(&l["text"]).lines().next().unwrap_or("").to_string() } else { match txt(&l["sent"]) { "photo" => "A photo".into(), "video" => "A video".into(), "file" => "A file".into(), _ => txt(&l["item_name"]).to_string() } }; let what = match self.name(num(&l["person"])) { Some(p) if !what.is_empty() => format!("{}: {what}", if num(&l["person"]) == me { "You".into() } else { p }), _ => what };
            h_flex().id(SharedString::from(format!("chat-{id}"))).role(Role::Button).aria_label(self.chat_name(c)).test_support().w_full().p(px(10.)).gap(px(10.)).rounded(px(10.)).cursor_pointer().map(|d| if on { d.bg(hue(VOLT, 0.16)) } else { d.hover(|s| s.bg(sheen(0.05))) }).on_click(cx.listener(move |a, _, w, cx| a.open_chat(id, w, cx))).child(v_flex().flex_1().min_w_0().child(div().w_full().truncate().font_weight(if un > 0 { FontWeight::SEMIBOLD } else { FontWeight::NORMAL }).child(self.chat_name(c))).child(quiet(what).w_full().truncate())).when(un > 0, |d| d.child(tag(un.to_string(), EMBER))) }).collect();
        // Someone there's no chat with yet.
        let alone: Vec<&Value> = arr(&self.me["people"]).iter().filter(|p| p["active"] == true && num(&p["id"]) != me && !chats.iter().any(|c| { let v = arr(&c["people"]); v.len() == 2 && v.iter().any(|x| x == &p["id"]) })).collect();
        let list = pane().w(px(270.)).h_full().p(px(10.)).flex().flex_col().gap(px(3.)).children(rows).when(!alone.is_empty(), |d| d.child(quiet("Start a chat with").px(px(10.)).pt(px(14.)).pb(px(4.))).children(alone.iter().map(|p| { let id = num(&p["id"]); h_flex().id(SharedString::from(format!("with-{id}"))).role(Role::Button).aria_label(format!("Start a chat with {}", txt(&p["name"]))).test_support().px(px(10.)).py(px(6.)).gap(px(10.)).rounded(px(10.)).cursor_pointer().hover(|s| s.bg(sheen(0.05))).child(face(p, 26.)).child(txt(&p["name"]).to_string()).on_click(cx.listener(move |a, _, w, cx| a.act("POST", "chats".into(), json!({ "people": [id] }), w, cx, |a, r, w, cx| if let Ok(v) = r { a.load(CHATS, w, cx); a.open_chat(num(&v["id"]), w, cx); }))) })));
        let cur = chats.iter().find(|c| num(&c["id"]) == self.chat_id); let seen_all = |id: i64| { let o: Vec<_> = arr(&self.reads).iter().filter(|r| num(&r[0]) != me).collect(); !o.is_empty() && o.iter().all(|r| num(&r[1]) >= id) }; let last = self.msgs.last().map_or(0, |m| num(&m["id"]));
        let mut before: Option<(i64, i64)> = None; let msgs: Vec<_> = self.msgs.iter().map(|m| { let (id, p, at) = (num(&m["id"]), num(&m["person"]), num(&m["at"])); let mine = p == me; let new = before.is_none_or(|(q, t)| q != p || at - t > 600); before = Some((p, at)); let files = arr(&m["files"]); let (pics, rest): (Vec<&Value>, Vec<&Value>) = files.iter().partition(|f| f["width"].is_number()); let text = txt(&m["text"]).to_string(); let ls = links(&text);
            let mut b = v_flex().max_w(px(520.)).gap(px(6.)).map(|d| if mine { d.items_end() } else { d.items_start() });
            if new { b = b.child(quiet(format!("{}{}", if mine { String::new() } else { self.name(p).map_or("Someone".into(), |n| n) + ", " }, sent(at, t, self.h24))).text_color(hue(FAINT, 1.))); }
            if !pics.is_empty() { let one = pics.len() == 1; b = b.child(h_flex().gap(px(6.)).flex_wrap().when(mine, |d| d.justify_end()).children(pics.iter().map(|f| { let (id, n) = (txt(&f["id"]).to_string(), txt(&f["name"]).to_string()); let (fw, fh) = (f["width"].as_f64().unwrap_or(4.) as f32, f["height"].as_f64().unwrap_or(3.).max(1.) as f32); let k = (if one { 340. } else { 200. } / fw).min(260. / fh); let (pw, ph) = (fw * k, fh * k); let (i2, n2) = (id.clone(), n.clone()); div().id(SharedString::from(format!("pic-{id}"))).role(Role::Button).aria_label(n.clone()).test_support().w(px(pw)).h(px(ph)).rounded(px(12.)).overflow_hidden().bg(sheen(0.06)).cursor_pointer().on_click(cx.listener(move |a, _, _, cx| a.show_big(i2.clone(), n2.clone(), cx))).when_some(self.pics.get(&id).cloned().flatten(), |d, i| d.child(img(i).size_full().object_fit(ObjectFit::Cover).rounded(px(12.)))) }))); }
            if !text.is_empty() { b = b.child(div().max_w(px(520.)).px(px(13.)).py(px(8.)).rounded(px(14.)).map(|d| if mine { d.bg(hue(VOLT, 0.26)).border_1().border_color(hue(VOLT, 0.35)) } else { d.bg(sheen(0.07)).border_1().border_color(sheen(0.09)) }).child(text)); }
            for (k, f) in rest.iter().enumerate() { let (i, n) = (txt(&f["id"]).to_string(), txt(&f["name"]).to_string()); let n2 = n.clone(); b = b.child(Button::new(SharedString::from(format!("file-{id}-{k}"))).small().secondary().icon(IconName::Download).label(n).tooltip("Save it in Downloads").on_click(cx.listener(move |a, _, w, cx| a.save_file(i.clone(), n2.clone(), w, cx)))); }
            for (k, l) in ls.into_iter().enumerate() { let host = l.split('/').nth(2).unwrap_or("").to_string(); b = b.child(Button::new(SharedString::from(format!("link-{id}-{k}"))).xsmall().ghost().icon(IconName::ExternalLink).label(format!("Open {host}")).on_click(move |_, _, cx| cx.open_url(&l))); }
            if let Some(i) = m["item"].as_i64() && let Some(n) = m["item_name"].as_str() { b = b.child(Button::new(SharedString::from(format!("about-{id}"))).small().secondary().icon(IconName::CircleCheck).label(n.to_string()).on_click(cx.listener(move |a, _, w, cx| { a.go(Page::Today, w, cx); a.open(i, w, cx); }))); }
            if mine && id == last && seen_all(id) { b = b.child(quiet("Seen").text_size(px(11.5)).text_color(hue(FAINT, 1.))); }
            h_flex().w_full().items_start().gap(px(9.)).when(new, |d| d.mt(px(8.))).when(mine, |d| d.justify_end()).when(!mine, |d| d.child(match self.person(p) { Some(p) if new => face(p, 28.).into_any_element(), _ => div().w(px(28.)).flex_shrink_0().into_any_element() })).child(b) }).collect();
        let files: Vec<_> = self.files.iter().enumerate().map(|(k, f)| Button::new(("drop", k)).small().secondary().icon(IconName::X).label(f.file_name().unwrap_or_default().to_string_lossy().into_owned()).tooltip("Leave it out").on_click(cx.listener(move |a, _, _, cx| { if k < a.files.len() { a.files.remove(k); } cx.notify(); }))).collect();
        let talk = glass().flex_1().min_w_0().h_full().flex().flex_col().overflow_hidden().child(h_flex().h(px(46.)).px(px(18.)).flex_shrink_0().border_b_1().border_color(sheen(0.08)).child(title(cur.map_or(String::new(), |c| self.chat_name(c)))))
            .child(div().id("talk").flex_1().min_h_0().overflow_y_scroll().track_scroll(&self.chat_end).child(v_flex().w_full().p(px(16.)).gap(px(5.)).when(self.earlier, |d| d.child(h_flex().w_full().justify_center().child(Button::new("earlier").small().ghost().label("Earlier messages").on_click(cx.listener(|a, _, w, cx| a.older(w, cx)))))).when(msgs.is_empty() && !self.reads.is_null(), |d| d.child(quiet("Nobody has said anything yet."))).children(msgs)))
            .child(v_flex().flex_shrink_0().p(px(12.)).gap(px(8.)).when(!files.is_empty(), |d| d.child(h_flex().gap(px(6.)).flex_wrap().children(files))).child(h_flex().items_end().gap(px(8.)).child(Button::new("attach").ghost().icon(IconName::Paperclip).tooltip("Add files or photos").accessibility_label("Add files or photos").on_click(cx.listener(|a, _, w, cx| a.attach(w, cx)))).child(div().flex_1().min_w_0().child(Textarea::new(&self.say).aria_label("Say something"))).child(Button::new("send").primary().icon(IconName::Send).label(if self.sending { "Sending" } else { "Send" }).disabled(self.sending).on_click(cx.listener(|a, _, w, cx| { a.say.update(cx, |s, cx| s.focus(w, cx)); a.send(w, cx); })))));
        h_flex().size_full().items_start().gap(px(10.)).child(list).child(talk).into_any_element()
    }
    fn settings_page(&self, cx: &mut Context<Self>) -> AnyElement {
        let line = |id: &'static str, name: &'static str, about: String, on: bool, f: fn(&mut Self, bool, &mut Window, &mut Context<Self>)| h_flex().w_full().min_h(px(54.)).gap(px(16.)).child(v_flex().flex_1().min_w_0().child(name).child(quiet(about))).child(Switch::new(id).checked(on).accessibility_label(name).on_click(cx.listener(move |a, on: &bool, w, cx| { f(a, *on, w, cx); cx.notify(); })));
        let me = &self.me["me"]; let base = self.srv.as_ref().map_or(String::new(), |s| s.base.clone());
        v_flex().w_full().max_w(px(760.)).gap(px(10.)).child(pane().child(h_flex().gap(px(14.)).when(me.is_object(), |d| d.child(face(me, 42.))).child(v_flex().flex_1().min_w_0().child(title(txt(&me["name"]).to_string())).child(quiet(format!("{base}{}", if txt(&self.me["version"]).is_empty() { String::new() } else { format!(", version {}", txt(&self.me["version"])) })))).child(Button::new("sign-out").small().secondary().icon(IconName::LogOut).label("Sign out").on_click(cx.listener(|a, _, w, cx| a.sign_out(w, cx))))))
            .child(pane().flex().flex_col().gap(px(4.)).child(title("On this PC")).child(line("notify", "Windows notifications", "For messages, things given to you, what's due and timers. RuneHearth goes in the Start menu, because Windows only shows them for programs there.".into(), self.keep.notify, |a, on, w, cx| { a.keep.notify = on; if on { a.belong(w, cx); } a.store(w, cx); })).child(line("stay", "Keep running when the window closes", "It stays by the clock, so notifications keep coming. Quit from its icon there.".into(), self.keep.stay, |a, on, w, cx| { a.keep.stay = on; a.store(w, cx); })).child(line("starts", "Start with Windows", "It starts by the clock, with no window.".into(), self.starts, |a, on, w, cx| if keep::start_with_windows(on) { a.starts = on } else { w.push_notification(Notification::error("Windows didn't allow that."), cx) })).child(line("hotkey", "Ctrl+Alt+H adds something from anywhere", "A small window opens over whatever you're doing.".into(), self.keep.hotkey, |a, on, w, cx| { a.keep.hotkey = on; a.tray.hotkey(on); a.store(w, cx); })))
            .child(pane().child(h_flex().gap(px(16.)).child(v_flex().flex_1().min_w_0().child(title("Everything else")).child(quiet("Meals, calendars, people, making boards, the kitchen screen and the photo frame are in the browser."))).child(Button::new("web").small().secondary().icon(IconName::ExternalLink).label("Open in the browser").on_click(cx.listener(|a, _, _, cx| a.web("today", cx)))))).into_any_element()
    }
    fn found(&self, q: &str, v: &[Value], cx: &mut Context<Self>) -> AnyElement {
        pane().child(h_flex().mb(px(4.)).gap(px(10.)).child(title(if v.is_empty() { format!("Nothing called \"{q}\"") } else { format!("Found {}", plural(v.len(), "thing")) }))).children(v.iter().take(60).enumerate().map(|(k, x)| { let mut x = x.clone(); x["due"] = x["item"]["vals"]["due"].clone(); x["days"] = json!(day(txt(&x["due"])).filter(|_| x["item"]["done"] != true).map_or(0, |d| days_between(self.today(), d))); if x["due"].is_null() { x["due"] = json!(""); } self.due_row(&x, k == 0, cx) })).into_any_element()
    }
    fn timer_chips(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let t = now() + self.ahead; h_flex().gap(px(6.)).occlude().children(arr(&self.timers["timers"]).iter().take(3).map(|x| { let id = num(&x["id"]); let left = x["left"].as_i64(); let ms = left.unwrap_or_else(|| num(&x["ends"]) - t); let over = left.is_none() && ms <= 0; let name = if txt(&x["name"]).is_empty() { "Timer" } else { txt(&x["name"]) }.to_string(); let c = if over { EMBER } else { VOLT }; let me = cx.entity().downgrade(); let paused = left.is_some();
            div().rounded_full().border_1().border_color(hue(c, 0.6)).bg(hue(c, 0.15)).when(over, |d| d.shadow(glow(EMBER, 0.6))).child(Button::new(SharedString::from(format!("timer-{id}"))).ghost().small().rounded_full().icon(IconName::Timer).label(if over { format!("{name} is done") } else if paused { format!("{name} {}, paused", words::left(ms)) } else { format!("{name} {}", words::left(ms)) }).dropdown_menu(move |mut m, _, _| { let list: Vec<(&str, Value)> = if over { vec![("Stop it", json!({ "do": "stop" })), ("One more minute", json!({ "do": "add", "secs": 60 }))] } else { vec![if paused { ("Go on", json!({ "do": "go" })) } else { ("Pause", json!({ "do": "pause" })) }, ("Add a minute", json!({ "do": "add", "secs": 60 })), ("Add five minutes", json!({ "do": "add", "secs": 300 })), ("Stop it", json!({ "do": "stop" }))] }; for (l, b) in list { let me = me.clone(); m = m.item(PopupMenuItem::new(l).on_click(move |_, w, cx| { let b = b.clone(); me.update(cx, |a, cx| a.timer(id, b, w, cx)).ok(); })); } m })) }))
            .child(Button::new("new-timer").ghost().small().icon(IconName::Timer).tooltip("Start a timer").accessibility_label("Start a timer").on_click(cx.listener(|a, _, w, cx| { a.timing = true; a.timer_name.update(cx, |s, cx| s.focus(w, cx)); cx.notify(); })))
    }
    fn shade(id: &'static str) -> Stateful<Div> { div().id(id).absolute().inset_0().bg(hue(0x05070c, 0.66)).occlude().flex().items_center().justify_center() }
    fn card(w: f32) -> Div { v_flex().w(px(w)).p(px(22.)).gap(px(14.)).rounded(px(16.)).bg(rgb(0x141a26)).border_1().border_color(sheen(0.16)).shadow(glow(VOLT, 0.25)).occlude() }
    fn timer_card(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        self.timing.then(|| Self::shade("timer-shade").on_click(cx.listener(|a, _, _, cx| { a.timing = false; cx.notify(); })).child(Self::card(500.).child(title("Start a timer")).child(quiet("It rings here, on the kitchen screen and on everyone's devices.")).child(Input::new(&self.timer_name).aria_label("What it's for")).child(h_flex().gap(px(7.)).flex_wrap().children([1, 3, 5, 10, 15, 20, 30, 45].map(|m| Button::new(("mins", m as usize)).small().secondary().label(format!("{m} min")).on_click(cx.listener(move |a, _, w, cx| a.start_timer(Some(m), w, cx)))))).child(h_flex().gap(px(8.)).child(div().flex_1().child(Input::new(&self.timer_mins).aria_label("Minutes"))).child(Button::new("timer-go").primary().label("Start").on_click(cx.listener(|a, _, w, cx| a.start_timer(None, w, cx)))))))
    }
    fn big_picture(&self, w: &Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (id, name) = self.big.clone()?; let i = self.pics.get(&format!("{id}!")).cloned().flatten().or_else(|| self.pics.get(&id).cloned().flatten()); let v = w.viewport_size(); let (mw, mh) = (f32::from(v.width) - 80., f32::from(v.height) - 130.); let n2 = name.clone();
        Some(Self::shade("big").bg(hue(0x05070c, 0.88)).flex_col().gap(px(14.)).on_click(cx.listener(|a, _, _, cx| { a.big = None; cx.notify(); })).children(i.map(|i| { let s = i.size(0); let (iw, ih) = (i32::from(s.width) as f32, i32::from(s.height) as f32); let k = (mw / iw).min(mh / ih).min(2.); img(i).w(px(iw * k)).h(px(ih * k)).rounded(px(10.)) })).child(h_flex().gap(px(10.)).occlude().child(quiet(name)).child(Button::new("big-save").small().secondary().icon(IconName::Download).label("Save").on_click(cx.listener(move |a, _, w, cx| a.save_file(id.clone(), n2.clone(), w, cx)))).child(Button::new("big-close").small().ghost().label("Close").on_click(cx.listener(|a, _, _, cx| { a.big = None; cx.notify(); })))))
    }
    fn door(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let new = self.fresh.clone(); v_flex().size_full().items_center().justify_center().pb(px(60.)).child(glass().w(px(420.)).p(px(28.)).flex().flex_col().gap(px(14.)).child(v_flex().items_center().gap(px(12.)).pb(px(6.)).child(mark(Rune::Berkano, 62.)).child(div().text_size(px(20.)).font_weight(FontWeight::SEMIBOLD).child("Your home, on this PC")).child(quiet("Sign in to the RuneHearth your home runs.")))
            .child(v_flex().gap(px(5.)).child(quiet("Where it is")).child(Input::new(&self.at).aria_label("Where it is"))).child(v_flex().gap(px(5.)).child(quiet("Name")).child(Input::new(&self.who).aria_label("Name"))).child(v_flex().gap(px(5.)).child(quiet("Password")).child(Input::new(&self.pass).aria_label("Password").mask_toggle()))
            .when_some(self.wrong.clone(), |d, m| d.child(div().text_size(px(13.)).text_color(hue(pale(EMBER), 1.)).child(m))).when_some(new, |d, b| d.child(div().text_size(px(13.)).text_color(hue(pale(EMBER), 1.)).child("Nobody has an account there yet. Set it up in the browser, then come back.")).child(Button::new("set-up").secondary().icon(IconName::ExternalLink).label("Set it up").on_click(move |_, _, cx| cx.open_url(&b))))
            .child(Button::new("sign-in").primary().w_full().label(if self.joining { "Signing in" } else { "Sign in" }).disabled(self.joining).on_click(cx.listener(|a, _, w, cx| a.join(w, cx)))))
    }
}
fn wide(c: &Value) -> f32 { match txt(&c["kind"]) { "status" | "choice" | "date" | "link" => 128., "people" => 92., "text" => 160., "money" | "number" => 100., _ => 84. } }

impl Render for RuneHearth {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let on = self.srv.is_some(); let base = div().id("runehearth").key_context("RuneHearth").track_focus(&self.focus).size_full().relative().text_color(hue(TEXT, 1.)).text_size(px(14.))
            .on_action(cx.listener(|a, _: &GoToday, w, cx| a.go(Page::Today, w, cx))).on_action(cx.listener(|a, _: &GoBoards, w, cx| a.go(Page::Boards, w, cx))).on_action(cx.listener(|a, _: &GoChat, w, cx| a.go(Page::Chat, w, cx))).on_action(cx.listener(|a, _: &GoSettings, w, cx| a.go(Page::Settings, w, cx))).on_action(cx.listener(|a, _: &AddThing, w, cx| a.quick(w, cx))).on_action(cx.listener(|a, _: &Back, w, cx| a.back(w, cx))).on_action(cx.listener(|a, _: &Find, w, cx| if a.srv.is_some() { a.search.update(cx, |s, cx| s.focus(w, cx)) }))
            .on_drop(cx.listener(|a, p: &ExternalPaths, w, cx| if a.page == Page::Chat && a.chat_id != 0 { a.pick_files(p.paths().to_vec(), w, cx) })).child(ambient());
        let bar = TitleBar::new().h(px(52.)).child(h_flex().w_full().h_full().gap(px(10.)).pl(px(8.)).child(mark(Rune::Berkano, 24.)).child(div().w(px(110.)).flex_shrink_0().text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("RuneHearth")).when(on, |d| d.child(div().flex_1()).child(h_flex().w(px(340.)).flex_shrink(1.).min_w(px(170.)).occlude().child(Input::new(&self.search).cleanable(true).aria_label("Search").rounded_full().bg(sheen(0.055)).prefix(Icon::new(IconName::Search).size(px(15.)).text_color(hue(MUTED, 1.))))).child(div().flex_1()).when(!self.kid(), |d| d.child(h_flex().occlude().child(Button::new("quick").small().primary().icon(IconName::Plus).label("Add").tooltip("Ctrl+N here, Ctrl+Alt+H anywhere").on_click(cx.listener(|a, _, w, cx| a.quick(w, cx)))))).child(self.timer_chips(cx)).child(div().w(px(8.)))));
        if !on { return base.child(v_flex().size_full().relative().child(bar).child(self.door(cx))); }
        let unread = num(&self.me["unread"]); let page = self.page; let rail = v_flex().w(px(84.)).h_full().flex_shrink_0().items_center().gap(px(6.)).pt(px(8.)).pb(px(10.)).children([(Page::Today, "today", IconName::House, "Today"), (Page::Boards, "boards", IconName::LayoutDashboard, "Boards"), (Page::Chat, "chat", IconName::MessageCircle, "Chat")].map(|(p, id, i, l)| div().relative().child(rail_button(id, i, l, page == p, cx.listener(move |a, _, w, cx| a.go(p, w, cx)))).when(p == Page::Chat && unread > 0, |d| d.child(div().absolute().top(px(5.)).right(px(12.)).min_w(px(17.)).h(px(17.)).px(px(4.)).rounded_full().bg(hue(EMBER, 1.)).text_color(rgb(0x1a0b00)).text_size(px(11.)).font_weight(FontWeight::SEMIBOLD).flex().items_center().justify_center().child(unread.min(99).to_string()))))).child(div().flex_1()).child(rail_button("settings", IconName::Settings, "Settings", page == Page::Settings, cx.listener(|a, _, w, cx| a.go(Page::Settings, w, cx))));
        let chat = page == Page::Chat && self.hits.is_none(); let inside = match (&self.hits, page) { (Some((q, v)), _) => self.found(q, v, cx), (_, Page::Today) => self.today_page(cx), (_, Page::Boards) => self.boards_page(cx), (_, Page::Chat) => self.chat_page(cx), (_, Page::Settings) => self.settings_page(cx) };
        let which = SharedString::from(format!("page-{}-{}-{}", page as u8, self.board_id, self.hits.is_some())); let gone = match &self.line { Line::Gone(m) if !self.me.is_null() => Some(m.clone()), _ => None };
        let main = v_flex().flex_1().min_w_0().h_full().when_some(gone, |d, m| d.child(h_flex().mb(px(8.)).mr(px(14.)).px(px(14.)).h(px(36.)).gap(px(10.)).rounded(px(10.)).bg(hue(EMBER, 0.14)).border_1().border_color(hue(EMBER, 0.4)).child(dot(EMBER)).child(div().text_size(px(13.)).child(format!("{m} This is how things were. Trying again."))))).child(if chat { div().flex_1().min_h_0().pr(px(14.)).pb(px(12.)).child(inside).into_any_element() } else { div().id(which).flex_1().min_h_0().child(div().size_full().overflow_y_scrollbar().child(div().w_full().pr(px(14.)).pb(px(16.)).child(inside))).into_any_element() });
        let side = self.sheet_pane(cx).filter(|_| !chat).map(|s| div().h_full().pr(px(14.)).pb(px(12.)).child(s)); let (card, big) = (self.timer_card(cx), self.big_picture(w, cx));
        base.child(v_flex().size_full().relative().child(bar).child(h_flex().flex_1().min_h_0().w_full().items_start().child(rail).child(main).children(side))).children(card).children(big)
    }
}

/// The small window that adds one thing.
struct Quick { s: Server, main: WeakEntity<RuneHearth>, boards: Vec<(i64, String, u32)>, board: i64, today: Date, due: Option<i64>, name: Entity<InputState>, wrong: Option<String>, busy: bool, focus: FocusHandle, _subs: Vec<Subscription> }
impl Quick {
    fn new(s: Server, main: WeakEntity<RuneHearth>, boards: Vec<(i64, String, u32)>, board: i64, today: Date, w: &mut Window, cx: &mut Context<Self>) -> Self {
        let name = cx.new(|cx| InputState::new(w, cx).placeholder("What needs doing?")); let subs = vec![cx.subscribe_in(&name, w, |a: &mut Self, _, e: &InputEvent, w, cx| match e { InputEvent::PressEnter { .. } => a.add(w, cx), InputEvent::Change => { a.wrong = None; cx.notify(); } _ => {} })]; name.update(cx, |s, cx| s.focus(w, cx)); w.activate_window(); Self { s, main, boards, board, today, due: None, name, wrong: None, busy: false, focus: cx.focus_handle(), _subs: subs }
    }
    fn add(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let n = self.name.read(cx).value().trim().to_string(); if self.busy { return; } if n.is_empty() { self.wrong = Some("Type what it is first.".into()); return cx.notify(); } let mut b = json!({ "name": n }); if let Some(d) = self.due { b["vals"] = json!({ "due": self.today.checked_add(jiff::Span::new().days(d)).unwrap_or(self.today).to_string() }); } let (s, board) = (self.s.clone(), self.board); self.busy = true; cx.notify();
        cx.spawn_in(w, async move |this, cx| { let r = cx.background_executor().spawn(async move { s.ask("POST", &format!("boards/{board}/items"), Some(&b)) }).await; this.update_in(cx, |a, w, cx| { a.busy = false; match r { Ok(_) => { a.main.update(cx, |m, _| { if m.keep.board != board { m.keep.board = board; m.keep.save().ok(); } }).ok(); w.remove_window(); } Err(f) => { a.wrong = Some(f.words()); cx.notify(); } } }).ok(); }).detach();
    }
}
impl Render for Quick {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let due = |l: &'static str, d: Option<i64>, on: bool, cx: &mut Context<Self>| chip(l, l, on, VOLT, "When it's due", cx.listener(move |a, _, _, cx| { a.due = d; cx.notify(); })).into_any_element(); let cur = self.boards.iter().find(|b| b.0 == self.board).cloned().unwrap_or_default(); let (list, me, at) = (self.boards.clone(), cx.entity().downgrade(), self.board);
        div().key_context("RuneHearthQuick").track_focus(&self.focus).size_full().relative().text_color(hue(TEXT, 1.)).text_size(px(14.)).bg(rgb(0x0b1019)).on_action(cx.listener(|_, _: &Back, w, _| w.remove_window())).child(ambient()).child(v_flex().size_full().relative().child(TitleBar::new().h(px(40.)).child(h_flex().gap(px(9.)).pl(px(8.)).child(mark(Rune::Berkano, 18.)).child(div().text_size(px(13.)).child("Add to RuneHearth"))))
            .child(v_flex().flex_1().px(px(18.)).pb(px(16.)).gap(px(14.)).child(Input::new(&self.name).aria_label("What needs doing?")).child(h_flex().gap(px(7.)).child(due("No date", None, self.due.is_none(), cx)).child(due("Today", Some(0), self.due == Some(0), cx)).child(due("Tomorrow", Some(1), self.due == Some(1), cx)).child(due("In a week", Some(7), self.due == Some(7), cx))).child(h_flex().flex_1().items_end().gap(px(10.)).child(dot(cur.2).mb(px(10.))).child(Button::new("which-board").secondary().label(cur.1).dropdown_menu(move |mut m, _, _| { for (id, n, _) in &list { let (id, me) = (*id, me.clone()); m = m.item(PopupMenuItem::new(n.clone()).checked(id == at).on_click(move |_, _, cx| { me.update(cx, |a, cx| { a.board = id; cx.notify(); }).ok(); })); } m.max_h(px(150.)).scrollable(true) })).child(div().flex_1().min_w_0().mb(px(7.)).text_size(px(12.5)).text_color(hue(pale(EMBER), 1.)).child(self.wrong.clone().unwrap_or_default())).child(Button::new("add-it").primary().label(if self.busy { "Adding" } else { "Add it" }).disabled(self.busy).on_click(cx.listener(|a, _, w, cx| a.add(w, cx)))))))
    }
}

pub fn run() {
    let quiet = std::env::args().any(|a| a == "--quiet"); if !shell::only_one(!quiet) { return; }
    gpui_kit::application().with_assets(RuneAssets).run(move |cx| {
        gpui_kit::init(cx); apply(cx); cx.set_app_identity(keep::APP, "RuneHearth"); let here = Some("RuneHearth");
        cx.bind_keys([KeyBinding::new("ctrl-1", GoToday, here), KeyBinding::new("ctrl-2", GoBoards, here), KeyBinding::new("ctrl-3", GoChat, here), KeyBinding::new("ctrl-4", GoSettings, here), KeyBinding::new("ctrl-n", AddThing, here), KeyBinding::new("ctrl-f", Find, here), KeyBinding::new("escape", Back, here), KeyBinding::new("escape", Back, Some("RuneHearthQuick"))]);
        cx.on_window_closed(|cx, _| if cx.windows().is_empty() { cx.quit() }).detach();
        let keep = Keep::load(); let hidden = quiet && !keep.token.is_empty() && keep.stay; let tray = Tray::start(keep.hotkey); let mut options = window_options("RuneHearth", cx); options.show = !hidden; options.focus = !hidden;
        gpui_kit::open_window(options, cx, move |w, cx| cx.new(|cx| RuneHearth::new(tray, keep, w, cx))).detach(); if !hidden { cx.activate(true); }
    });
}
