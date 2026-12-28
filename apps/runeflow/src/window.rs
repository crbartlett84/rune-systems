use gpui_kit::assets::IconName;
use gpui_kit::component::{
    Disableable as _, Icon, Sizable as _, Size as Scale, TitleBar, WindowExt as _,
    button::{Button, ButtonVariant, ButtonVariants as _}, h_flex, input::{Input, InputEvent, InputState}, menu::{PopupMenu, PopupMenuItem},
    notification::Notification, scroll::ScrollableElement as _, table::{Column, ColumnSort, DataTable, TableDelegate, TableEvent, TableState}, v_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rune_ui::*;
use runeflow::{engine::{Engine, Picture}, model::*, net};
use std::{collections::{HashMap, HashSet, VecDeque}, net::IpAddr, sync::{Arc, atomic::Ordering::Relaxed}, time::Duration};

actions!(runeflow, [Find, ShowProcesses, ShowFlows, ShowPorts, ShowHistory, TogglePause, SaveList, Deselect]);

const GRAPH: usize = 60;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum View { Processes, Flows, Ports, History }
impl View {
    fn title(self) -> &'static str { match self { View::Processes => "Processes", View::Flows => "Flows", View::Ports => "Listening ports", View::History => "History" } }
    fn empty(self) -> &'static str { match self { View::Processes => "No program is using the network that way.", View::Flows => "No flows match.", View::Ports => "No listening ports match.", View::History => "Nothing has closed yet. Flows and ports land here when they end." } }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
enum Filter { Tcp, Udp, V4, V6, In, Out, Connected, HideLocal, Beyond, Flagged, Listening }

#[derive(Clone)]
struct ProcRow { proc: Arc<Proc>, ports: usize, beyond: usize, flows: usize, traffic: Option<(u64, u64)>, rate: (u64, u64), change: Change }
#[derive(Clone)]
enum Row { Proc(ProcRow), End(Endpoint) }
impl Row {
    fn proc(&self) -> &Arc<Proc> { match self { Row::Proc(p) => &p.proc, Row::End(e) => &e.proc } }
    fn pick(&self) -> Pick { match self { Row::Proc(p) => Pick::Proc(p.proc.pid, p.proc.started), Row::End(e) => Pick::End(e.id) } }
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Pick { Proc(u32, Option<u64>), End(u64) }

struct Rows {
    view: View, rows: Vec<Row>, pic: Picture, admin: bool, picked: Option<Pick>,
    sort: HashMap<View, (&'static str, ColumnSort)>, widths: HashMap<(View, bool), Vec<Pixels>>, icons: Icons, app: WeakEntity<RuneFlow>,
}
type Icons = Arc<HashMap<String, Arc<RenderImage>>>;

/// (key, heading, width, numbers sit right)
type Col = (&'static str, &'static str, f32, bool);
/// `tight` leaves out what the details panel already shows, while it is open.
fn columns(view: View, admin: bool, tight: bool) -> Vec<Col> {
    let mut c: Vec<Col> = match view {
        View::Processes => vec![("name", "Process", 250., false), ("pid", "PID", 76., true), ("ports", "Ports", 74., true), ("flows", "Flows", 74., true), ("publisher", "Publisher", 210., false), ("parent", "Launched by", 170., false)],
        View::Flows => vec![("name", "Process", 210., false), ("pid", "PID", 72., true), ("remote", "Connected to", 270., false), ("rport", "Port", 128., false), ("state", "State", 128., false), ("local", "From", 190., false), ("age", "Open for", 96., true)],
        View::Ports => vec![("lport", "Port", 84., true), ("proto", "Type", 66., false), ("service", "Known as", 180., false), ("name", "Process", 210., false), ("pid", "PID", 72., true), ("reach", "Reachable from", 140., false), ("address", "Address", 180., false), ("clients", "Connected", 96., true)],
        View::History => vec![("name", "Process", 210., false), ("pid", "PID", 72., true), ("remote", "Connected to", 270., false), ("rport", "Port", 128., false), ("local", "From", 190., false), ("closed", "Closed", 104., true), ("lasted", "Lasted", 96., true)],
    };
    if admin && matches!(view, View::Processes | View::Flows) {
        let at = c.iter().position(|c| c.0 == "publisher" || c.0 == "age").unwrap();
        c.insert(at, ("rx", "Received", 96., true)); c.insert(at, ("tx", "Sent", 96., true));
    }
    if tight {
        let drop: &[&str] = match view { View::Processes => &["parent"], View::Flows => &["local", "age"], View::Ports => &["reach", "clients"], View::History => &["local", "lasted"] };
        c.retain(|c| !drop.contains(&c.0));
    }
    c
}
/// The column that takes up the slack, and never gets squeezed below its own width.
fn stretches(view: View) -> &'static str { match view { View::Processes => "publisher", View::Flows | View::History => "remote", View::Ports => "service" } }

fn clock(ms: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::*};
    unsafe {
        let t = ms * 10_000 + 116_444_736_000_000_000;
        let (f, mut u, mut l): (FILETIME, SYSTEMTIME, SYSTEMTIME) = (FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 }, std::mem::zeroed(), std::mem::zeroed());
        FileTimeToSystemTime(&f, &mut u);
        SystemTimeToTzSpecificLocalTime(std::ptr::null(), &u, &mut l);
        let mut today: SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut today);
        let time = format!("{:02}:{:02}:{:02}", l.wHour, l.wMinute, l.wSecond);
        if (l.wYear, l.wMonth, l.wDay) == (today.wYear, today.wMonth, today.wDay) { time } else { format!("{}-{:02}-{:02} {}", l.wYear, l.wMonth, l.wDay, &time[..5]) }
    }
}
fn publisher(t: &Trust, p: &Proc) -> String {
    match t { Trust::Signed(s) => s.clone(), Trust::StorePackage => p.company.clone().unwrap_or_else(|| "Store app".into()), Trust::Unsigned => "Not signed".into(), Trust::Bad(_) => "Signature problem".into(), Trust::Checking => "Checking".into(), Trust::Unreadable => "Windows won't say".into(), Trust::Windows => "Part of Windows".into() }
}
fn remote_name(e: &Endpoint, pic: &Picture) -> String {
    if let Some(p) = &e.peer { return format!("{} on this PC", p.name); }
    match e.key.remote { Some(r) => pic.host(r.ip()).map(str::to_string).unwrap_or_else(|| r.ip().to_string()), None if e.key.proto == Proto::Tcp => "Stopped listening".into(), None => "UDP port closed".into() }
}
fn port_text(port: u16) -> String { match port_name(port) { Some(n) => format!("{port} {n}"), None => port.to_string() } }
/// What a port is for, then the Windows service that opened it.
fn known_as(e: &Endpoint) -> String {
    let port = port_name(e.key.local.port());
    let service = e.service.as_deref().filter(|s| !s.eq_ignore_ascii_case(&e.proc.name));
    match (port, service) { (Some(p), Some(s)) => format!("{p}, {s}"), (Some(p), None) => p.into(), (None, Some(s)) => s.into(), _ => String::new() }
}
fn clients(port: &Endpoint, pic: &Picture) -> usize {
    pic.flows.iter().filter(|e| e.closed.is_none() && belongs(e, port)).count()
}
fn belongs(flow: &Endpoint, port: &Endpoint) -> bool {
    flow.key.proto == port.key.proto && flow.direction == Direction::In && flow.key.local.port() == port.key.local.port() && (port.key.local.ip().is_unspecified() || port.key.local.ip() == flow.key.local.ip())
}

impl Rows {
    fn tight(&self) -> bool { self.picked.is_some() }
    fn layout(&self) -> (View, bool) { (self.view, self.tight()) }
    fn text(&self, r: &Row, key: &str) -> String {
        let p = r.proc();
        match (key, r) {
            ("name", _) => p.name.clone(),
            ("pid", _) => if p.pid == 0 { String::new() } else { p.pid.to_string() },
            ("publisher", _) => publisher(&self.pic.trust_of(p), p),
            ("parent", _) => p.launched_by.first().map(|x| x.1.clone()).unwrap_or_default(),
            ("ports", Row::Proc(x)) => if x.ports == 0 { String::new() } else { x.ports.to_string() },
            ("flows", Row::Proc(x)) => if x.flows == 0 { String::new() } else { x.flows.to_string() },
            ("tx", _) => self.traffic(r).map(|t| bytes(t.0)).unwrap_or_default(),
            ("rx", _) => self.traffic(r).map(|t| bytes(t.1)).unwrap_or_default(),
            (_, Row::End(e)) => match key {
                "remote" => remote_name(e, &self.pic),
                "rport" => port_text(e.key.remote.map_or(e.key.local.port(), |r| r.port())),
                "state" => e.state.label().into(),
                "local" | "address" => if key == "address" { address(e) } else { e.key.local.to_string() },
                "age" => e.created.map(|_| lasted(self.pic.at.saturating_sub(e.since()))).unwrap_or_default(),
                "lport" => e.key.local.port().to_string(),
                "proto" => if e.key.proto == Proto::Tcp { "TCP" } else { "UDP" }.into(),
                "service" => known_as(e),
                "reach" => if e.beyond_this_pc() { "Beyond this PC" } else { "This PC only" }.into(),
                "clients" => { let n = clients(e, &self.pic); if n == 0 { String::new() } else { n.to_string() } }
                "closed" => e.closed.map(clock).unwrap_or_default(),
                "lasted" => e.closed.map(|c| lasted(c.saturating_sub(e.since()))).unwrap_or_default(),
                _ => String::new(),
            },
            _ => String::new(),
        }
    }
    fn traffic(&self, r: &Row) -> Option<(u64, u64)> { match r { Row::Proc(p) => p.traffic, Row::End(e) => e.traffic } }
    fn sort_rows(&mut self) {
        let (key, dir) = self.sort.get(&self.view).copied().filter(|s| s.1 != ColumnSort::Default).unwrap_or(match self.view { View::Ports => ("lport", ColumnSort::Ascending), View::History => ("closed", ColumnSort::Descending), _ => ("name", ColumnSort::Ascending) });
        let mut rows = std::mem::take(&mut self.rows);
        let number = |r: &Row| -> Option<u64> {
            Some(match (key, r) {
                ("pid", _) => r.proc().pid as u64, ("ports", Row::Proc(p)) => p.ports as u64, ("flows", Row::Proc(p)) => p.flows as u64,
                ("tx", _) => self.traffic(r).map_or(0, |t| t.0 + 1), ("rx", _) => self.traffic(r).map_or(0, |t| t.1 + 1),
                ("lport", Row::End(e)) => e.key.local.port() as u64, ("rport", Row::End(e)) => e.key.remote.map_or(e.key.local.port(), |r| r.port()) as u64,
                ("age", Row::End(e)) => self.pic.at.saturating_sub(e.since()), ("closed", Row::End(e)) => e.closed.unwrap_or(0), ("lasted", Row::End(e)) => e.closed.unwrap_or(0).saturating_sub(e.since()),
                ("clients", Row::End(e)) => clients(e, &self.pic) as u64,
                _ => return None,
            })
        };
        let mut keyed: Vec<((Option<u64>, String), (String, u64), Row)> = rows.drain(..).map(|r| {
            let n = number(&r);
            let t = if n.is_some() { String::new() } else { self.text(&r, key).to_lowercase() };
            let tie = match &r { Row::Proc(p) => p.proc.pid as u64, Row::End(e) => e.id };
            ((n, t), (r.proc().name.to_lowercase(), tie), r)
        }).collect();
        keyed.sort_by(|a, b| { let o = a.0.cmp(&b.0); (if dir == ColumnSort::Descending { o.reverse() } else { o }).then_with(|| a.1.cmp(&b.1)) });
        self.rows = keyed.into_iter().map(|k| k.2).collect();
    }
    fn icon(&self, p: &Proc, side: f32) -> AnyElement {
        match p.path.as_ref().and_then(|p| self.icons.get(p)) {
            Some(i) => img(i.clone()).size(px(side)).flex_shrink_0().into_any_element(),
            None => Icon::new(IconName::AppWindow).size(px(side)).text_color(hue(FAINT, 1.)).into_any_element(),
        }
    }
}
/// The address part of a port, in words where there are words for it.
fn address(e: &Endpoint) -> String {
    let ip = e.key.local.ip();
    if ip.is_unspecified() { if ip.is_ipv4() { "Every IPv4 address".into() } else { "Every IPv6 address".into() } } else { ip.to_string() }
}

impl TableDelegate for Rows {
    fn columns_count(&self, _: &App) -> usize { columns(self.view, self.admin, self.tight()).len() }
    fn rows_count(&self, _: &App) -> usize { self.rows.len() }
    fn column(&self, i: usize, _: &App) -> Column {
        let (key, name, w, right) = columns(self.view, self.admin, self.tight())[i];
        let width = self.widths.get(&self.layout()).and_then(|v| v.get(i).copied()).unwrap_or(px(w));
        let mut c = Column::new(key, name).width(width).min_width(px(if key == stretches(self.view) { 180. } else { 56. })).movable(false);
        c.sort = Some(self.sort.get(&self.view).filter(|s| s.0 == key).map_or(ColumnSort::Default, |s| s.1));
        if right { c.text_right() } else { c }
    }
    fn fill_column(&self, i: usize, _: &App) -> bool { !self.widths.contains_key(&self.layout()) && columns(self.view, self.admin, self.tight())[i].0 == stretches(self.view) }
    fn perform_sort(&mut self, i: usize, sort: ColumnSort, _: &mut Window, cx: &mut Context<TableState<Self>>) {
        self.sort.insert(self.view, (columns(self.view, self.admin, self.tight())[i].0, sort));
        self.sort_rows();
        cx.notify();
    }
    fn render_th(&mut self, i: usize, _: &mut Window, cx: &mut Context<TableState<Self>>) -> impl IntoElement {
        let (key, name, _, right) = columns(self.view, self.admin, self.tight())[i];
        // The whole heading sorts, not only the small arrow beside it. Numbers start with the largest.
        div().id(("heading", i)).size_full().flex().items_center().when(right, |d| d.justify_end()).cursor_pointer().child(name).on_click(cx.listener(move |t, _: &ClickEvent, _, cx| {
            let d = t.delegate_mut();
            let now = d.sort.get(&d.view).filter(|s| s.0 == key).map(|s| s.1);
            let (first, second) = if right { (ColumnSort::Descending, ColumnSort::Ascending) } else { (ColumnSort::Ascending, ColumnSort::Descending) };
            d.sort.insert(d.view, (key, if now == Some(first) { second } else { first }));
            d.sort_rows();
            t.refresh(cx);
        }))
    }
    fn render_tr(&mut self, i: usize, _: &mut Window, _: &mut Context<TableState<Self>>) -> Stateful<Div> {
        let r = &self.rows[i];
        let change = match r { Row::Proc(p) => p.change, Row::End(e) if self.view != View::History => e.highlight(self.pic.at), _ => Change::None };
        let picked = self.picked == Some(r.pick());
        div().id(("row", i)).when_some(match change { Change::New => Some(NEW), Change::Changed => Some(CHANGED), Change::Gone => Some(GONE), Change::None => None }, |d, c| d.bg(hue(c, 0.13)))
            .when(picked, |d| d.bg(linear_gradient(90., linear_color_stop(hue(VOLT, 0.34), 0.), linear_color_stop(hue(VOLT, 0.10), 1.))))
    }
    fn render_td(&mut self, row: usize, col: usize, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement {
        let (key, ..) = columns(self.view, self.admin, self.tight())[col];
        let Some(r) = self.rows.get(row) else { return div().into_any_element() };
        let t = self.text(r, key);
        let right = columns(self.view, self.admin, self.tight())[col].3;
        let base = div().w_full().truncate();
        // A line height of the full row keeps smaller type centred beside larger.
        let mono = |d: Div| d.font_family(MONO).text_size(px(12.5)).line_height(px(23.)).when(right, |d| d.text_right());
        match key {
            "name" => {
                let trust = self.pic.trust_of(r.proc());
                h_flex().w_full().gap(px(9.)).child(self.icon(r.proc(), 18.)).child(div().min_w_0().truncate().child(t))
                    .when(trust.flagged(), |d| d.child(Icon::new(IconName::ShieldAlert).size(px(14.)).text_color(hue(EMBER, 1.)).flex_shrink_0())).into_any_element()
            }
            "remote" => {
                let Row::End(e) = r else { return base.into_any_element() };
                let (icon, tip) = if e.is_port() { (IconName::EthernetPort, "A port, not a flow") } else if e.direction == Direction::In { (IconName::ArrowDownLeft, "Came in") } else { (IconName::ArrowUpRight, "Went out") };
                let named = t.parse::<IpAddr>().is_err();
                h_flex().w_full().gap(px(8.)).child(div().id(("dir", row)).tooltip(move |w, cx| gpui_kit::component::tooltip::Tooltip::new(tip).build(w, cx)).child(Icon::new(icon).size(px(14.)).text_color(hue(if e.direction == Direction::Out { VOLT } else { EMBER }, 1.))))
                    .child(div().min_w_0().truncate().when(e.is_port(), |d| d.text_color(hue(MUTED, 1.))).when(!named, |d| d.font_family(MONO).text_size(px(12.5))).child(t)).into_any_element()
            }
            "ports" => mono(base).text_color(hue(EMBER, 1.)).child(t).into_any_element(),
            "flows" | "clients" => mono(base).text_color(hue(VOLT, 1.)).child(t).into_any_element(),
            "lport" => mono(base).text_color(hue(EMBER, 1.)).font_weight(FontWeight::SEMIBOLD).child(t).into_any_element(),
            "publisher" => { let bad = self.pic.trust_of(r.proc()).flagged(); base.text_color(hue(if bad { EMBER } else { MUTED }, 1.)).child(t).into_any_element() }
            "state" => { let Row::End(e) = r else { return base.into_any_element() }; base.text_color(hue(if e.state == State::Open { TEXT } else { MUTED }, 1.)).child(t).into_any_element() }
            "reach" => { let out = t.starts_with("Beyond"); base.text_color(hue(if out { TEXT } else { MUTED }, 1.)).child(t).into_any_element() }
            "pid" | "tx" | "rx" | "closed" | "local" => mono(base).text_color(hue(MUTED, 1.)).child(t).into_any_element(),
            "parent" | "proto" | "address" | "age" | "lasted" => base.text_color(hue(MUTED, 1.)).child(t).into_any_element(),
            _ => base.child(t).into_any_element(),
        }
    }
    fn cell_label(&self, r: usize, c: usize, _: &App) -> Option<SharedString> { Some(self.text(self.rows.get(r)?, columns(self.view, self.admin, self.tight())[c].0).into()) }
    fn cell_text(&self, r: usize, c: usize, _: &App) -> String { self.rows.get(r).map(|row| self.text(row, columns(self.view, self.admin, self.tight())[c].0)).unwrap_or_default() }
    fn render_empty(&mut self, _: &mut Window, _: &mut Context<TableState<Self>>) -> impl IntoElement { h_flex().size_full().justify_center().text_color(hue(MUTED, 1.)).child(if self.pic.at == 0 { "Reading Windows' connection tables" } else { self.view.empty() }) }
    fn context_menu(&mut self, i: usize, menu: PopupMenu, _: &mut Window, _: &mut Context<TableState<Self>>) -> PopupMenu {
        let Some(r) = self.rows.get(i).cloned() else { return menu };
        let p = r.proc().clone();
        let app = self.app.clone();
        let act = |label: &str, icon: IconName, f: fn(&mut RuneFlow, &Row, &mut Window, &mut Context<RuneFlow>)| { let (app, r) = (app.clone(), r.clone()); PopupMenuItem::new(label.to_string()).icon(icon).on_click(move |_, w, cx| { app.update(cx, |a, cx| f(a, &r, w, cx)).ok(); }) };
        let mut menu = menu.item(act("Copy row", IconName::Copy, |a, r, _, cx| { let v = columns(a.view, a.admin, a.tight()).iter().map(|c| a.table.read(cx).delegate().text(r, c.0)).collect::<Vec<_>>().join("\t"); cx.write_to_clipboard(ClipboardItem::new_string(v)); }));
        if p.pid != 0 { menu = menu.item(act("Show only this process", IconName::Funnel, |a, r, w, cx| a.search_for(format!("pid:{}", r.proc().pid), w, cx))); }
        if let Row::End(e) = &r && let Some(remote) = e.key.remote {
            menu = menu.item(act("Copy remote address", IconName::Copy, |_, r, _, cx| if let Row::End(e) = r && let Some(x) = e.key.remote { cx.write_to_clipboard(ClipboardItem::new_string(x.ip().to_string())); }));
            if is_public(remote.ip()) { menu = menu.item(act("Who owns this address", IconName::IdCard, |a, r, _, cx| { a.pick(Some(r.pick()), cx); if let Row::End(e) = r && let Some(x) = e.key.remote { a.look_up(x.ip(), cx); } })); }
        }
        if p.path.is_some() { menu = menu.item(act("Open file location", IconName::FolderOpen, |_, r, _, _| if let Some(p) = &r.proc().path { rune_win::elevate::show_in_explorer(p); })); }
        if self.view != View::History {
            menu = menu.separator();
            if let Row::End(e) = &r && e.key.proto == Proto::Tcp && e.key.remote.is_some() { menu = menu.item(act("Close connection", IconName::Unplug, |a, r, w, cx| if let Row::End(e) = r { a.close_flow(e, w, cx) })); }
            if p.pid > 4 { menu = menu.item(act("End process", IconName::CircleX, |a, r, w, cx| a.end_process(r.proc().clone(), w, cx)).danger()); }
        }
        menu
    }
}

enum Lookup { Asking, Found(String), Failed(String) }

pub struct RuneFlow {
    engine: Arc<Engine>, seen: u64, pic: Picture, admin: bool, view: View, filters: HashMap<View, HashSet<Filter>>, query: String, paused: bool,
    search: Entity<InputState>, table: Entity<TableState<Rows>>, picked: Option<Pick>, speeds: VecDeque<(u64, u64)>,
    icons: Icons, icons_asked: HashSet<String>, lookups: HashMap<IpAddr, Lookup>, focus: FocusHandle, _subs: Vec<Subscription>,
}

impl RuneFlow {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let admin = rune_win::elevate::is_elevated();
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search a program, address, port or service"));
        let app = cx.weak_entity();
        let table = cx.new(|cx| TableState::new(Rows { view: View::Processes, rows: vec![], pic: Default::default(), admin, picked: None, sort: Default::default(), widths: Default::default(), icons: Default::default(), app }, window, cx).col_selectable(false).col_movable(false));
        let subs = vec![
            cx.subscribe(&search, |a: &mut Self, s, e: &InputEvent, cx| if let InputEvent::Change = e { a.query = s.read(cx).value().to_string(); a.rebuild(cx); }),
            cx.subscribe(&table, |a: &mut Self, t, e: &TableEvent, cx| match e {
                TableEvent::SelectRow(i) => { let p = t.read(cx).delegate().rows.get(*i).map(Row::pick); a.pick(p, cx); }
                TableEvent::ColumnWidthsChanged(w) => { let w = w.clone(); t.update(cx, |t, _| { let d = t.delegate_mut(); let l = d.layout(); d.widths.insert(l, w); }); }
                _ => {}
            }),
        ];
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(Duration::from_millis(80)).await;
            if this.update(cx, |a, cx| a.tick(cx)).is_err() { break; }
        }).detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        Self { engine: Engine::start(), seen: 0, pic: Default::default(), admin, view: View::Processes, filters: Default::default(), query: String::new(), paused: false, search, table, picked: None, speeds: VecDeque::new(), icons: Default::default(), icons_asked: Default::default(), lookups: Default::default(), focus, _subs: subs }
    }

    fn tick(&mut self, cx: &mut Context<Self>) {
        let g = self.engine.generation();
        if g == self.seen || self.paused { return; }
        self.seen = g;
        self.pic = self.engine.picture();
        self.speeds.push_back(self.pic.speed);
        while self.speeds.len() > GRAPH { self.speeds.pop_front(); }
        self.fetch_icons(cx);
        self.rebuild(cx);
    }

    fn fetch_icons(&mut self, cx: &mut Context<Self>) {
        let want: Vec<String> = self.pic.flows.iter().filter_map(|e| e.proc.path.clone()).filter(|p| self.icons_asked.insert(p.clone())).collect();
        if want.is_empty() { return; }
        cx.spawn(async move |this, cx| {
            let got = cx.background_executor().spawn(async move { want.into_iter().filter_map(|p| Some((rune_win::icon::of(&p)?, p))).collect::<Vec<_>>() }).await;
            this.update(cx, |a, cx| {
                let mut all = (*a.icons).clone();
                for (px, path) in got { if let Some(b) = image::RgbaImage::from_raw(32, 32, px) { all.insert(path, Arc::new(RenderImage::new(smallvec::SmallVec::from_elem(image::Frame::new(b), 1)))); } }
                a.icons = Arc::new(all);
                a.rebuild(cx);
            }).ok();
        }).detach();
    }

    fn tight(&self) -> bool { self.picked.is_some() }
    fn has(&self, f: Filter) -> bool { self.filters.get(&self.view).is_some_and(|s| s.contains(&f)) }
    fn toggle(&mut self, f: Filter, cx: &mut Context<Self>) {
        let s = self.filters.entry(self.view).or_default();
        if !s.remove(&f) {
            // Opposites replace each other: both at once would hide everything or nothing.
            let other = match f { Filter::Tcp => Some(Filter::Udp), Filter::Udp => Some(Filter::Tcp), Filter::V4 => Some(Filter::V6), Filter::V6 => Some(Filter::V4), Filter::In => Some(Filter::Out), Filter::Out => Some(Filter::In), _ => None };
            if let Some(o) = other { s.remove(&o); }
            s.insert(f);
        }
        self.rebuild(cx);
    }
    fn passes(&self, e: &Endpoint) -> bool {
        let trust = self.pic.trust_of(&e.proc);
        let local = e.key.remote.is_some_and(|r| r.ip().is_loopback()) || e.peer.is_some();
        (!self.has(Filter::Tcp) || e.key.proto == Proto::Tcp) && (!self.has(Filter::Udp) || e.key.proto == Proto::Udp)
            && (!self.has(Filter::V4) || e.key.local.is_ipv4()) && (!self.has(Filter::V6) || e.key.local.is_ipv6())
            && (!self.has(Filter::In) || e.direction == Direction::In) && (!self.has(Filter::Out) || e.direction == Direction::Out)
            && (!self.has(Filter::Connected) || e.state == State::Open) && !(self.has(Filter::HideLocal) && local)
            && (!self.has(Filter::Beyond) || e.beyond_this_pc()) && (!self.has(Filter::Flagged) || trust.flagged())
            && matches(&self.query, e, e.key.remote.and_then(|r| self.pic.host(r.ip())), &publisher(&trust, &e.proc))
    }

    fn rows(&self) -> Vec<Row> {
        match self.view {
            View::Flows => self.pic.flows.iter().filter(|e| !e.is_port() && self.passes(e)).cloned().map(Row::End).collect(),
            View::Ports => self.pic.flows.iter().filter(|e| e.is_port() && self.passes(e)).cloned().map(Row::End).collect(),
            View::History => self.pic.history.iter().filter(|e| self.passes(e)).cloned().map(Row::End).collect(),
            View::Processes => {
                let (listening, connected) = (self.has(Filter::Listening), self.has(Filter::Connected));
                let mut by: HashMap<(u32, Option<u64>), (ProcRow, bool)> = HashMap::new();
                for e in &self.pic.flows {
                    // Flows with no owner left are not a process.
                    if e.proc.pid == 0 { continue; }
                    let trust = self.pic.trust_of(&e.proc);
                    if self.has(Filter::Flagged) && !trust.flagged() { continue; }
                    let hit = matches(&self.query, e, e.key.remote.and_then(|r| self.pic.host(r.ip())), &publisher(&trust, &e.proc));
                    let (r, any) = by.entry((e.proc.pid, e.proc.started)).or_insert_with(|| (ProcRow { proc: e.proc.clone(), ports: 0, beyond: 0, flows: 0, traffic: None, rate: (0, 0), change: Change::None }, false));
                    *any |= hit;
                    if e.closed.is_none() {
                        if e.is_port() { r.ports += 1; r.beyond += e.beyond_this_pc() as usize; } else { r.flows += 1; }
                        if let Some(t) = e.traffic { let a = r.traffic.get_or_insert((0, 0)); a.0 += t.0; a.1 += t.1; }
                        r.rate.0 += e.rate.0; r.rate.1 += e.rate.1;
                    }
                }
                by.into_values().filter(|(r, any)| *any && (!listening || r.ports > 0) && (!connected || r.flows > 0)).map(|(mut r, _)| { if r.ports + r.flows == 0 { r.change = Change::Gone; } Row::Proc(r) }).collect()
            }
        }
    }

    fn rebuild(&mut self, cx: &mut Context<Self>) {
        let rows = self.rows();
        let (view, pic, icons, picked) = (self.view, self.pic.clone(), self.icons.clone(), self.picked);
        self.table.update(cx, |t, cx| {
            let d = t.delegate_mut();
            let moved = d.view != view;
            let reshaped = moved || d.tight() != picked.is_some();
            (d.view, d.pic, d.icons, d.rows, d.picked) = (view, pic, icons, rows, picked);
            d.sort_rows();
            if reshaped { t.refresh(cx); }
            if moved { t.clear_selection(cx); if !t.delegate().rows.is_empty() { t.scroll_to_row(0, cx); } } else {
                // Keep the table's own place on the picked row, so the arrow keys carry on from it.
                let at = picked.and_then(|p| t.delegate().rows.iter().position(|r| r.pick() == p));
                if t.selected_row() != at { match at { Some(_) => {} None => t.clear_selection(cx) } }
                cx.notify();
            }
        });
        cx.notify();
    }
    fn show(&mut self, v: View, cx: &mut Context<Self>) { self.view = v; self.rebuild(cx); }
    fn show_with(&mut self, v: View, f: Filter, cx: &mut Context<Self>) { self.view = v; self.filters.entry(v).or_default().insert(f); self.rebuild(cx); }
    fn pick(&mut self, p: Option<Pick>, cx: &mut Context<Self>) {
        self.picked = p;
        self.table.update(cx, |t, cx| { let was = t.delegate().tight(); t.delegate_mut().picked = p; if was != p.is_some() { t.refresh(cx); } cx.notify(); });
        cx.notify();
    }
    fn search_for(&mut self, q: String, w: &mut Window, cx: &mut Context<Self>) { self.query = q.clone(); self.search.update(cx, |s, cx| s.set_value(q, w, cx)); self.rebuild(cx); }

    fn look_up(&mut self, ip: IpAddr, cx: &mut Context<Self>) {
        if matches!(self.lookups.get(&ip), Some(Lookup::Asking | Lookup::Found(_))) { return; }
        self.lookups.insert(ip, Lookup::Asking);
        cx.spawn(async move |this, cx| {
            let r = cx.background_executor().spawn(async move { net::who_owns(ip) }).await;
            this.update(cx, |a, cx| { a.lookups.insert(ip, match r { Ok(t) => Lookup::Found(t), Err(e) => Lookup::Failed(e) }); cx.notify(); }).ok();
        }).detach();
        cx.notify();
    }
    fn close_flow(&mut self, e: &Endpoint, w: &mut Window, cx: &mut Context<Self>) {
        let key = e.key;
        let what = format!("{} to {}", e.proc.name, remote_name(e, &self.pic));
        w.open_alert_dialog(cx, move |d, _, _| {
            let what2 = what.clone();
            sheet(d).title("Close this connection?").description(format!("{what}. The program may open it again straight away.")).show_cancel(true).ok_text("Close connection").on_ok(move |_, w, cx| {
                w.push_notification(match net::close(&key) { Ok(()) => Notification::success(format!("Closed {what2}")), Err(m) => Notification::error(m) }, cx); true
            })
        });
    }
    fn end_process(&mut self, p: Arc<Proc>, w: &mut Window, cx: &mut Context<Self>) {
        w.open_alert_dialog(cx, move |d, _, _| {
            let q = p.clone();
            let svc = if p.services.is_empty() { String::new() } else { format!(" It runs these Windows services, which will stop: {}.", p.services.join(", ")) };
            sheet(d).title(format!("End {}?", p.name)).description(format!("Process {} closes at once and anything unsaved in it is lost.{svc}", p.pid)).show_cancel(true).ok_text("End process").ok_variant(ButtonVariant::Danger).on_ok(move |_, w, cx| {
                w.push_notification(match rune_win::process::end(q.pid, q.started) { Ok(()) => Notification::success(format!("Ended {}", q.name)), Err(m) => Notification::error(m) }, cx); true
            })
        });
    }
    fn save(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let t = self.table.read(cx).delegate();
        let cols = columns(self.view, self.admin, self.tight());
        // A byte mark first, so Excel reads names in any language.
        let mut out = String::from("\u{feff}") + &cols.iter().map(|c| csv(c.1)).collect::<Vec<_>>().join(",") + "\r\n";
        for r in &t.rows { out += &cols.iter().map(|c| csv(&t.text(r, c.0))).collect::<Vec<_>>().join(","); out += "\r\n"; }
        let n = t.rows.len();
        let dir = std::env::var("USERPROFILE").map(|p| std::path::Path::new(&p).join("Documents")).unwrap_or_default();
        let ask = cx.prompt_for_new_path(&dir, Some(&format!("RuneFlow {}.csv", self.view.title().to_lowercase())));
        cx.spawn_in(w, async move |_, cx| {
            let Ok(Ok(Some(path))) = ask.await else { return };
            let note = match std::fs::write(&path, out) { Ok(()) => Notification::success(format!("Saved {n} rows to {}", path.display())), Err(e) => Notification::error(format!("Couldn't save there: {e}")) };
            cx.update(|w, cx| w.push_notification(note, cx)).ok();
        }).detach();
    }

    fn header(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let live = |f: &dyn Fn(&&Endpoint) -> bool| self.pic.flows.iter().filter(|e| e.closed.is_none()).filter(f).count();
        let flows = live(&|e| !e.is_port() && e.state == State::Open);
        let beyond = live(&|e| e.beyond_this_pc());
        let flagged = self.pic.flows.iter().filter(|e| e.closed.is_none() && self.pic.trust_of(&e.proc).flagged()).map(|e| e.proc.pid).collect::<HashSet<_>>().len();
        let (down, up) = self.speeds.back().copied().unwrap_or_default();
        let speed = |icon: IconName, c: u32, v: u64| h_flex().gap(px(6.)).child(Icon::new(icon).size(px(14.)).text_color(hue(c, 1.))).child(div().w(px(84.)).font_family(MONO).text_size(px(14.)).child(format!("{}/s", bytes(v))));
        let count = |id: &'static str, n: usize, label: &'static str, c: u32, go: fn(&mut Self, &mut Context<Self>)| {
            glass().id(id).role(Role::Button).aria_label(format!("{n} {label}")).test_support().w(px(148.)).h(px(76.)).px(px(16.)).flex().flex_col().justify_center().cursor_pointer().hover(|s| s.border_color(hue(c, 0.6)))
                .child(div().text_size(px(24.)).line_height(px(30.)).font_weight(FontWeight::SEMIBOLD).text_color(if n == 0 { hue(MUTED, 1.) } else { hue(c, 1.) }).child(n.to_string()))
                .child(div().text_size(px(12.)).text_color(hue(MUTED, 1.)).child(label)).on_click(cx.listener(move |a, _, _, cx| go(a, cx)))
        };
        h_flex().w_full().gap(px(12.))
            .child(glass().flex_1().min_w_0().h(px(76.)).overflow_hidden().flex().child(v_flex().w(px(138.)).flex_shrink_0().pl(px(16.)).justify_center().gap(px(5.)).child(speed(IconName::ArrowDown, VOLT, down)).child(speed(IconName::ArrowUp, EMBER, up)))
                .child(div().flex_1().min_w_0().h_full().py(px(8.)).pr(px(1.)).child(graph(self.speeds.iter().map(|s| s.0).collect(), self.speeds.iter().map(|s| s.1).collect(), GRAPH))))
            .child(count("count-flows", flows, "connected flows", VOLT, |a, cx| a.show_with(View::Flows, Filter::Connected, cx)))
            .child(count("count-beyond", beyond, "ports beyond this PC", EMBER, |a, cx| a.show_with(View::Ports, Filter::Beyond, cx)))
            .child(count("count-flagged", flagged, "unverified programs", EMBER, |a, cx| a.show_with(View::Processes, Filter::Flagged, cx)))
    }

    fn filter_row(&self, cramped: bool, cx: &mut Context<Self>) -> impl IntoElement {
        let set: &[(Filter, &'static str, u32, &'static str)] = match self.view {
            View::Processes => &[(Filter::Listening, "Listening", EMBER, "Has a port open"), (Filter::Connected, "Connected", VOLT, "Has a flow"), (Filter::Flagged, "Unverified", EMBER, "Not signed, or its signature has a problem")],
            View::Flows => &[(Filter::Connected, "Connected", VOLT, "Leave out flows that are opening or closing"), (Filter::In, "Came in", EMBER, "Started by the other end"), (Filter::Out, "Went out", VOLT, "Started by this PC"), (Filter::HideLocal, "Hide this PC", VOLT, "Leave out programs on this PC talking to each other"), (Filter::V4, "IPv4", VOLT, "Only IPv4"), (Filter::V6, "IPv6", VOLT, "Only IPv6")],
            View::Ports => &[(Filter::Beyond, "Beyond this PC", EMBER, "Not limited to this PC. The firewall may still block it"), (Filter::Tcp, "TCP", VOLT, "Only TCP"), (Filter::Udp, "UDP", VOLT, "Only UDP"), (Filter::V4, "IPv4", VOLT, "Only IPv4"), (Filter::V6, "IPv6", VOLT, "Only IPv6")],
            View::History => &[(Filter::In, "Came in", EMBER, "Started by the other end"), (Filter::Out, "Went out", VOLT, "Started by this PC"), (Filter::HideLocal, "Hide this PC", VOLT, "Leave out programs on this PC talking to each other")],
        };
        let n = self.table.read(cx).delegate().rows.len();
        h_flex().w_full().h(px(34.)).gap(px(8.))
            .child(div().text_size(px(19.)).font_weight(FontWeight::SEMIBOLD).child(self.view.title())).child(div().ml(px(2.)).mr(px(10.)).pt(px(3.)).text_color(hue(MUTED, 1.)).child(n.to_string()))
            .child(h_flex().flex_1().min_w_0().overflow_hidden().h_full().gap(px(8.)).pl(px(1.)).children(set.iter().map(|&(f, label, c, tip)| chip(SharedString::from(format!("filter-{label}")), label, self.has(f), c, tip, cx.listener(move |a, _, _, cx| a.toggle(f, cx))))))
            .when(self.view == View::History && n > 0, |d| d.child(Button::new("clear").ghost().small().icon(IconName::Trash).label("Clear history").on_click(cx.listener(|a, _, _, _| a.engine.clear_history()))))
            .child(Button::new("save").ghost().small().icon(IconName::Download).when(!cramped, |b| b.label("Save as CSV")).tooltip("Save this list as a CSV file").on_click(cx.listener(|a, _, w, cx| a.save(w, cx))))
    }

    fn detail(&self, wide: f32, cx: &mut Context<Self>) -> Option<AnyElement> {
        let mut picked: Option<Endpoint> = None;
        let proc = match self.picked? {
            Pick::Proc(pid, start) => self.pic.flows.iter().chain(self.pic.history.iter()).find(|e| e.proc.pid == pid && e.proc.started == start)?.proc.clone(),
            Pick::End(id) => { let e = self.pic.flows.iter().chain(self.pic.history.iter()).find(|e| e.id == id)?.clone(); let p = e.proc.clone(); picked = Some(e); p }
        };
        let icon = self.table.read(cx).delegate().icon(&proc, 32.);
        let trust = self.pic.trust_of(&proc);
        let mine: Vec<&Endpoint> = self.pic.flows.iter().filter(|e| e.closed.is_none() && proc.pid != 0 && e.proc.pid == proc.pid).collect();
        let mut ports: Vec<&Endpoint> = mine.iter().copied().filter(|e| e.is_port()).collect();
        ports.sort_by_key(|e| (!e.beyond_this_pc(), e.key.local.port(), e.key.proto, e.key.local.ip()));
        let mut flows: Vec<&Endpoint> = mine.iter().copied().filter(|e| !e.is_port()).collect();
        flows.sort_by_key(|e| (e.state != State::Open, e.id));
        let mono = |s: String| div().font_family(MONO).text_size(px(12.5)).child(s);
        let heading = |t: String| div().mt(px(18.)).mb(px(6.)).text_size(px(13.)).font_weight(FontWeight::SEMIBOLD).child(t);

        let mut body = v_flex().w_full().px(px(18.)).pb(px(18.));
        if let Trust::Bad(why) = &trust { body = body.child(warning(why.clone())); }
        if trust == Trust::Unsigned { body = body.child(warning("Nobody has signed this program, so Windows can't say who made it. That's common for small and home-made tools.".into())); }

        if let Some(e) = &picked {
            let mut card = v_flex().gap(px(7.));
            if let Some(r) = e.key.remote {
                let name = remote_name(e, &self.pic);
                if name != r.ip().to_string() { card = card.child(fact("Connected to", div().child(name))); }
                card = card.child(fact("Address", mono(r.ip().to_string()))).child(fact("Port", div().child(port_text(r.port()))));
                card = card.child(fact("From", mono(e.key.local.to_string()))).child(fact("Direction", div().child(match (e.direction, &e.peer) { (_, Some(_)) => "Stays on this PC", (Direction::In, _) => "Came in from the other end", _ => "Went out from this PC" })));
            } else {
                card = card.child(fact("Port", div().text_color(hue(EMBER, 1.)).font_weight(FontWeight::SEMIBOLD).child(format!("{} {}", e.key.local.port(), if e.key.proto == Proto::Tcp { "TCP" } else { "UDP" }))));
                let k = known_as(e); if !k.is_empty() { card = card.child(fact("Known as", div().child(k))); }
                card = card.child(fact("Address", div().child(address(e)))).child(fact("Reachable", div().child(if e.beyond_this_pc() { "Beyond this PC, unless the firewall blocks it" } else { "From this PC only" })));
            }
            card = card.child(fact("State", div().child(e.state.label())));
            if e.created.is_some() || e.closed.is_some() { card = card.child(fact("Opened", mono(clock(e.since())))); }
            if let Some(c) = e.closed { card = card.child(fact("Closed", mono(format!("{}, after {}", clock(c), lasted(c.saturating_sub(e.since())))))); }
            if let Some((tx, rx)) = e.traffic { card = card.child(fact("Data", div().child(format!("{} sent, {} received since RuneFlow started counting", bytes(tx), bytes(rx))))); }
            if let Some(r) = e.key.remote.filter(|r| is_public(r.ip())) {
                let ip = r.ip();
                card = match self.lookups.get(&ip) {
                    None => card.child(h_flex().mt(px(4.)).child(Button::new("whois").small().secondary().icon(IconName::IdCard).label("Who owns this address").on_click(cx.listener(move |a, _, _, cx| a.look_up(ip, cx))))),
                    Some(Lookup::Asking) => card.child(fact("Owner", div().text_color(hue(MUTED, 1.)).child("Asking the registry"))),
                    Some(Lookup::Failed(m)) => card.child(fact("Owner", div().text_color(hue(GONE, 1.)).child(m.clone()))),
                    Some(Lookup::Found(t)) => {
                        let (who, country, range) = registrant(t);
                        let full = t.clone();
                        card.child(fact("Owner", div().child(who.unwrap_or_else(|| "Not stated".into())))).when_some(country, |c, v| c.child(fact("Country", div().child(v)))).when_some(range, |c, v| c.child(fact("Range", mono(v))))
                            .child(h_flex().child(Button::new("copy-whois").small().ghost().icon(IconName::Copy).label("Copy the full record").on_click(move |_, w, cx| { cx.write_to_clipboard(ClipboardItem::new_string(full.clone())); w.push_notification(Notification::success("Copied the registry record"), cx); })))
                    }
                };
            }
            if e.closed.is_none() && e.key.proto == Proto::Tcp && !e.is_port() {
                let ec = e.clone();
                card = card.child(h_flex().child(Button::new("close-flow").small().secondary().icon(IconName::Unplug).label("Close connection").on_click(cx.listener(move |a, _, w, cx| a.close_flow(&ec, w, cx)))));
            }
            body = body.child(div().mt(px(14.)).p(px(14.)).rounded(px(10.)).bg(sheen(0.045)).border_1().border_color(hue(if e.is_port() { EMBER } else { VOLT }, 0.35)).child(card));
            if e.is_port() {
                let on: Vec<Endpoint> = self.pic.flows.iter().filter(|f| f.closed.is_none() && belongs(f, e)).cloned().collect();
                if !on.is_empty() { body = body.child(heading(format!("Connected to this port, {}", on.len()))).child(self.stave(on.iter().collect(), "client", cx)); }
            }
        }

        if proc.pid != 0 {
            if !ports.is_empty() { body = body.child(heading(format!("Listening on {}", plural(ports.len(), "port")))).child(self.stave(ports, "port", cx)); }
            if !flows.is_empty() { body = body.child(heading(plural(flows.len(), "flow"))).child(self.stave(flows, "flow", cx)); }
            let mut facts = v_flex().gap(px(7.));
            facts = facts.child(fact("Publisher", div().when(trust.flagged(), |d| d.text_color(hue(EMBER, 1.))).child(publisher(&trust, &proc))));
            if !proc.launched_by.is_empty() { facts = facts.child(fact("Launched by", v_flex().children(proc.launched_by.iter().map(|(pid, n)| h_flex().gap(px(8.)).child(n.clone()).child(div().font_family(MONO).text_size(px(12.)).text_color(hue(FAINT, 1.)).child(pid.to_string())))))); }
            if !proc.services.is_empty() { facts = facts.child(fact("Services", v_flex().children(proc.services.iter().map(|s| div().child(s.clone()))))); }
            if let Some(s) = proc.started { facts = facts.child(fact("Started", mono(clock(s)))); }
            if let Some(u) = &proc.user { facts = facts.child(fact("Runs as", div().child(u.clone()))); }
            if let Some(p) = &proc.path { facts = facts.child(long("File", p.clone())); }
            if let Some(c) = &proc.command { facts = facts.child(long("Command", c.chars().take(600).collect())); }
            if proc.user.is_none() && proc.pid > 4 && !self.admin { facts = facts.child(div().text_size(px(12.5)).text_color(hue(MUTED, 1.)).child("Windows shares more about this one with an administrator.")); }
            body = body.child(heading("About this process".into())).child(facts);
        }

        let (p1, p2, pid) = (proc.clone(), proc.clone(), proc.pid);
        Some(glass().w(px(wide)).h_full().flex_shrink_0().flex().flex_col().overflow_hidden()
            .child(h_flex().w_full().p(px(18.)).pb(px(14.)).gap(px(12.)).border_b_1().border_color(sheen(0.07)).child(icon)
                .child(v_flex().flex_1().min_w_0().child(div().truncate().text_size(px(16.)).font_weight(FontWeight::SEMIBOLD).child(proc.name.clone())).child(div().truncate().text_size(px(12.5)).text_color(hue(MUTED, 1.)).child(if pid == 0 { "Its program had already let go of this flow".to_string() } else { format!("{}PID {pid}", proc.description.as_ref().map(|d| format!("{d}, ")).unwrap_or_default()) })))
                .child(Button::new("close-detail").ghost().small().icon(IconName::X).tooltip("Close details").on_click(cx.listener(|a, _, _, cx| a.pick(None, cx)))))
            .child(div().flex_1().min_h_0().child(div().id("detail-scroll").size_full().overflow_y_scrollbar().child(body)))
            .when(pid > 4, |g| g.child(h_flex().w_full().p(px(12.)).gap(px(8.)).border_t_1().border_color(sheen(0.07))
                .child(Button::new("open-file").small().secondary().flex_1().icon(IconName::FolderOpen).label("File location").disabled(p1.path.is_none()).on_click(move |_, w, cx| if let Some(p) = &p1.path && !rune_win::elevate::show_in_explorer(p) { w.push_notification(Notification::error("File Explorer didn't open."), cx) }))
                .child(Button::new("end-process").small().danger().outline().flex_1().icon(IconName::CircleX).label("End process").on_click(cx.listener(move |a, _, w, cx| a.end_process(p2.clone(), w, cx))))))
            .into_any_element())
    }

    /// Ports or flows drawn as branches off the process that owns them.
    fn stave(&self, items: Vec<&Endpoint>, kind: &'static str, cx: &mut Context<Self>) -> impl IntoElement {
        const MOST: usize = 60;
        const H: f32 = 30.;
        let total = items.len();
        let shown = total.min(MOST);
        v_flex().w_full().children(items.into_iter().take(MOST).enumerate().map(|(i, e)| {
            let port = e.is_port();
            let c = if port { EMBER } else { VOLT };
            let (left, right) = if port {
                (format!("{}", e.key.local.port()), { let k = known_as(e); format!("{}{}", if k.is_empty() { String::new() } else { format!("{k}, ") }, if e.beyond_this_pc() { "beyond this PC" } else { "this PC only" }) + if e.key.local.is_ipv6() { ", IPv6" } else { "" } })
            } else if kind == "client" { (e.key.remote.map(|r| r.to_string()).unwrap_or_default(), e.peer.as_ref().map(|p| p.name.clone()).unwrap_or_else(|| remote_name(e, &self.pic))) }
            else { (remote_name(e, &self.pic), e.key.remote.map(|r| port_text(r.port())).unwrap_or_default()) };
            let id = e.id;
            let label = format!("{left} {right}");
            h_flex().id((kind, i)).role(Role::Button).aria_label(label).test_support().w_full().h(px(H)).rounded(px(6.)).cursor_pointer().hover(|s| s.bg(sheen(0.06)))
                .child(twig(c, if i + 1 == shown { Twig::Last } else { Twig::Middle }, H))
                .child(div().min_w_0().flex_1().truncate().text_size(px(13.)).when(port, |d| d.font_family(MONO).flex_none().w(px(58.))).child(left))
                .when(port, |d| d.child(div().w(px(34.)).text_size(px(11.5)).text_color(hue(FAINT, 1.)).child(if e.key.proto == Proto::Tcp { "TCP" } else { "UDP" })))
                .child(div().pl(px(8.)).pr(px(6.)).text_size(px(12.)).text_color(hue(MUTED, 1.)).truncate().when(!port, |d| d.max_w(px(130.)).flex_shrink_0()).when(port, |d| d.flex_1().min_w_0()).child(right))
                .on_click(cx.listener(move |a, _, _, cx| a.pick(Some(Pick::End(id)), cx)))
        })).when(total > MOST, |d| d.child(div().pl(px(24.)).pt(px(4.)).text_size(px(12.)).text_color(hue(MUTED, 1.)).child(format!("and {} more in the {} view", total - MOST, if kind == "port" { "Ports" } else { "Flows" }))))
    }

    fn status(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let every = self.engine.every_ms.load(Relaxed);
        let names = self.engine.resolve.load(Relaxed);
        let dot = if self.paused { EMBER } else { NEW };
        h_flex().w_full().h(px(30.)).px(px(6.)).gap(px(6.)).text_size(px(12.)).text_color(hue(MUTED, 1.))
            .child(div().size(px(7.)).ml(px(6.)).mr(px(2.)).rounded_full().bg(hue(dot, 1.)).shadow(glow(dot, 0.7)))
            .child(if self.paused { "Paused. Still recording to history".to_string() } else { format!("Watching {} processes", self.pic.processes) })
            .child(div().w(px(10.)))
            .child(Button::new("speed").ghost().xsmall().label(format!("Updates every {}", if every < 1000 { "half second".into() } else if every == 1000 { "second".to_string() } else { format!("{} seconds", every / 1000) })).tooltip("Change how often the list updates").on_click(cx.listener(|a, _, _, cx| { let n = match a.engine.every_ms.load(Relaxed) { 500 => 1000, 1000 => 2000, 2000 => 5000, _ => 500 }; a.engine.every_ms.store(n, Relaxed); cx.notify(); })))
            .child(Button::new("names").ghost().xsmall().label(if names { "Names on" } else { "Names off" }).tooltip("Show names for addresses. Uses this PC's DNS cache, then its DNS server").on_click(cx.listener(|a, _, _, cx| { let on = !a.engine.resolve.load(Relaxed); a.engine.resolve.store(on, Relaxed); cx.notify(); })))
            .child(div().flex_1()).child(concat!("RuneFlow ", env!("CARGO_PKG_VERSION"))).child(div().w(px(6.)))
    }
}
/// Confirmation boxes sit on solid glass, so what is behind can't be misread.
fn sheet(d: gpui_kit::component::dialog::AlertDialog) -> gpui_kit::component::dialog::AlertDialog { d.bg(rgb(0x141a26)).border_1().border_color(sheen(0.16)).rounded(px(14.)).margin_top(px(210.)) }
/// A long value on its own line, with the full width to wrap in.
fn long(label: &'static str, value: String) -> impl IntoElement {
    v_flex().gap(px(3.)).text_size(px(13.)).child(div().text_color(hue(MUTED, 1.)).child(label)).child(div().w_full().font_family(MONO).text_size(px(12.5)).child(value))
}
fn plural(n: usize, what: &str) -> String { format!("{n} {what}{}", if n == 1 { "" } else { "s" }) }
fn warning(text: String) -> impl IntoElement {
    h_flex().mt(px(14.)).p(px(12.)).gap(px(10.)).items_start().rounded(px(10.)).bg(hue(EMBER, 0.11)).border_1().border_color(hue(EMBER, 0.35)).text_size(px(13.))
        .child(Icon::new(IconName::ShieldAlert).size(px(17.)).text_color(hue(EMBER, 1.)).flex_shrink_0()).child(div().flex_1().min_w_0().child(text))
}

impl Focusable for RuneFlow { fn focus_handle(&self, _: &App) -> FocusHandle { self.focus.clone() } }
impl Render for RuneFlow {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let narrow = window.viewport_size().width < px(1240.);
        let cramped = narrow && self.picked.is_some();
        let go = |v: View| cx.listener(move |a: &mut Self, _: &ClickEvent, _, cx| a.show(v, cx));
        let rail = v_flex().w(px(84.)).h_full().flex_shrink_0().items_center().gap(px(6.)).pt(px(8.)).pb(px(8.))
            .child(rail_button("nav-processes", IconName::AppWindow, "Processes", self.view == View::Processes, go(View::Processes)))
            .child(rail_button("nav-flows", IconName::Waypoints, "Flows", self.view == View::Flows, go(View::Flows)))
            .child(rail_button("nav-ports", IconName::EthernetPort, "Ports", self.view == View::Ports, go(View::Ports)))
            .child(rail_button("nav-history", IconName::ClockFading, "History", self.view == View::History, go(View::History)))
            .child(div().flex_1())
            .child(rail_button("pause", if self.paused { IconName::Play } else { IconName::Pause }, if self.paused { "Resume" } else { "Pause" }, false, cx.listener(|a, _, _, cx| { a.paused = !a.paused; cx.notify(); })));
        let bar = TitleBar::new().h(px(52.)).child(h_flex().w_full().h_full().gap(px(10.)).pl(px(8.))
            .child(mark(Rune::Fehu, 24.)).child(div().w(px(150.)).text_size(px(15.)).font_weight(FontWeight::SEMIBOLD).child("RuneFlow"))
            .child(div().flex_1())
            .child(div().w(px(440.)).flex_shrink(1.).min_w(px(200.)).occlude().child(Input::new(&self.search).cleanable(true).aria_label("Search").rounded_full().bg(sheen(0.055)).prefix(Icon::new(IconName::Search).size(px(15.)).text_color(hue(MUTED, 1.)))))
            .child(div().flex_1())
            .child(div().w(px(184.)).flex().justify_end().pr(px(10.)).occlude().map(|d| if self.admin { d.child(tag("Administrator", VOLT)) } else {
                d.child(Button::new("admin").ghost().small().icon(IconName::ShieldCheck).label("Run as administrator").tooltip("Adds data sent and received for each flow, details of Windows' own processes, and closing connections").on_click(cx.listener(|_, _, w, cx| if rune_win::elevate::restart_as_admin() { cx.quit() } else { w.push_notification(Notification::info("Still running without administrator rights."), cx) })))
            })));
        let detail = self.detail(if narrow { 340. } else { 384. }, cx);
        div().id("runeflow").key_context("RuneFlow").track_focus(&self.focus).size_full().relative().text_color(hue(TEXT, 1.))
            .on_action(cx.listener(|a, _: &Find, w, cx| a.search.update(cx, |s, cx| s.focus(w, cx))))
            .on_action(cx.listener(|a, _: &ShowProcesses, _, cx| a.show(View::Processes, cx))).on_action(cx.listener(|a, _: &ShowFlows, _, cx| a.show(View::Flows, cx)))
            .on_action(cx.listener(|a, _: &ShowPorts, _, cx| a.show(View::Ports, cx))).on_action(cx.listener(|a, _: &ShowHistory, _, cx| a.show(View::History, cx)))
            .on_action(cx.listener(|a, _: &TogglePause, _, cx| { a.paused = !a.paused; cx.notify(); })).on_action(cx.listener(|a, _: &SaveList, w, cx| a.save(w, cx))).on_action(cx.listener(|a, _: &Deselect, _, cx| a.pick(None, cx)))
            .child(ambient())
            .child(v_flex().size_full().relative().child(bar).child(h_flex().flex_1().min_h_0().w_full().items_start().child(rail)
                .child(v_flex().flex_1().min_w_0().h_full().gap(px(12.)).pr(px(14.)).child(self.header(cx))
                    .child(h_flex().flex_1().min_h_0().w_full().gap(px(12.)).items_start()
                        .child(v_flex().flex_1().min_w_0().h_full().gap(px(10.)).child(self.filter_row(cramped, cx))
                            .child(glass().flex_1().min_h_0().w_full().overflow_hidden().child(DataTable::new(&self.table).bordered(false).stripe(false).with_size(Scale::Size(px(36.))).accessibility_label(self.view.title()))))
                        .children(detail))
                    .child(self.status(cx)))))
    }
}

pub fn run() {
    gpui_kit::application().with_assets(RuneAssets).run(|cx| {
        gpui_kit::init(cx);
        apply(cx);
        cx.bind_keys([
            KeyBinding::new("ctrl-f", Find, None), KeyBinding::new("ctrl-1", ShowProcesses, None), KeyBinding::new("ctrl-2", ShowFlows, None), KeyBinding::new("ctrl-3", ShowPorts, None), KeyBinding::new("ctrl-4", ShowHistory, None),
            KeyBinding::new("ctrl-p", TogglePause, None), KeyBinding::new("ctrl-s", SaveList, None), KeyBinding::new("escape", Deselect, Some("RuneFlow")),
        ]);
        cx.on_window_closed(|cx, _| if cx.windows().is_empty() { cx.quit() }).detach();
        let options = window_options("RuneFlow", cx);
        gpui_kit::open_window(options, cx, |window, cx| cx.new(|cx| RuneFlow::new(window, cx))).detach();
        cx.activate(true);
    });
}
