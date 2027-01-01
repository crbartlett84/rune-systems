//! A terminal on this PC. What's typed in it goes to the shell and nowhere else: not to a log, and not to a model.
//! RuneCloud can put text on its prompt, never the Enter that would run it.
use crate::{inventory::Thing, tools::{self, Kind}};
use alacritty_terminal::{Term as Grid, event::{Event, EventListener, WindowSize}, event_loop::{EventLoop, EventLoopSender, Msg}, grid::{Dimensions, Scroll}, index::{Column, Line, Point, Side}, selection::{Selection, SelectionType}, sync::FairMutex, term::{Config, TermMode, cell::Flags}, tty, vte::ansi::{Color, CursorShape, NamedColor}};
use serde_json::Value;
use std::{borrow::Cow, path::PathBuf, sync::{Arc, Mutex, OnceLock, atomic::{AtomicBool, Ordering}}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Is { Power, Cmd, Bash }
#[derive(Debug, Clone, PartialEq)] pub struct Shell { pub name: &'static str, pub is: Is, pub path: PathBuf }
/// Tells the panel which subscription Azure PowerShell is on, each time the prompt comes back. That's kept inside the shell, so nothing else can know.
const PROMPT: &str = "$global:RuneCloudPrompt = $function:prompt; function global:prompt { $n = ''; if (Get-Module Az.Accounts) { try { $n = (Get-AzContext).Subscription.Name } catch {} }; $Host.UI.RawUI.WindowTitle = 'runecloud|' + $n; & $global:RuneCloudPrompt }";
/// The shells on this PC, the best first.
pub fn shells() -> Vec<Shell> {
    if crate::demo::on() { return vec![]; }
    let mut o = vec![]; if let Some(path) = tools::find(Kind::PowerShell) { o.push(Shell { name: "PowerShell 7", is: Is::Power, path }); }
    #[cfg(windows)] if let Some(s) = std::env::var_os("SystemRoot").map(|r| PathBuf::from(r).join("System32")) { for (name, is, p) in [("Windows PowerShell", Is::Power, s.join(r"WindowsPowerShell\v1.0\powershell.exe")), ("Command Prompt", Is::Cmd, s.join("cmd.exe"))] { if p.is_file() { o.push(Shell { name, is, path: p }); } } }
    #[cfg(not(windows))] o.push(Shell { name: "bash", is: Is::Bash, path: "/bin/bash".into() }); o
}

#[derive(Default)] struct Heard { title: String, ended: bool }
#[derive(Clone)] struct Ear { heard: Arc<Mutex<Heard>>, fresh: Arc<AtomicBool>, back: Arc<OnceLock<EventLoopSender>>, size: Arc<Mutex<WindowSize>> }
impl EventListener for Ear {
    fn send_event(&self, e: Event) {
        let reply = |s: String| if let Some(t) = self.back.get() { t.send(Msg::Input(Cow::Owned(s.into_bytes()))).ok(); };
        match e { Event::PtyWrite(s) => reply(s), Event::TextAreaSizeRequest(f) => reply(f(*self.size.lock().unwrap())), Event::Title(t) => self.heard.lock().unwrap().title = t, Event::ResetTitle => self.heard.lock().unwrap().title.clear(), Event::Exit | Event::ChildExit(_) => self.heard.lock().unwrap().ended = true,
            // A program in the terminal can ask to read or fill the clipboard. It doesn't get to.
            Event::ClipboardLoad(..) | Event::ClipboardStore(..) => return, _ => {} }
        self.fresh.store(true, Ordering::Release);
    }
}
#[derive(Clone, Copy)] struct Size { cols: usize, rows: usize }
impl Dimensions for Size { fn total_lines(&self) -> usize { self.rows } fn screen_lines(&self) -> usize { self.rows } fn columns(&self) -> usize { self.cols } }

/// Letters that look alike, next to each other.
#[derive(Debug, Clone, PartialEq)] pub struct Span { pub col: usize, pub cells: usize, pub text: String, pub fg: u32, pub bg: Option<u32>, pub bold: bool, pub italic: bool, pub under: bool }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Screen { pub rows: Vec<Vec<Span>>, /** Row, column, and whether it's a block. */ pub cursor: Option<(usize, usize, bool)>, /** How far back it's scrolled, and how far it goes. */ pub back: (usize, usize) }
pub struct Term { pub shell: Shell, grid: Arc<FairMutex<Grid<Ear>>>, tx: EventLoopSender, ear: Ear }
impl Drop for Term { fn drop(&mut self) { self.tx.send(Msg::Shutdown).ok(); } }
impl Term {
    pub fn open(shell: Shell, cols: usize, rows: usize) -> Result<Self, String> {
        let size = Size { cols: cols.max(20), rows: rows.max(3) }; let win = WindowSize { num_lines: size.rows as u16, num_cols: size.cols as u16, cell_width: 8, cell_height: 17 }; let ear = Ear { heard: Arc::default(), fresh: Arc::new(AtomicBool::new(true)), back: Arc::default(), size: Arc::new(Mutex::new(win)) };
        let args: Vec<String> = match shell.is { Is::Power => ["-NoLogo", "-NoExit", "-Command", PROMPT].map(String::from).to_vec(), Is::Cmd => vec!["/k".into(), "echo off & prompt $P$G & echo on & cls".into()], Is::Bash => vec!["--norc".into(), "--noprofile".into()] };
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from); let mut o = tty::Options { shell: Some(tty::Shell::new(shell.path.display().to_string(), args)), working_directory: home, drain_on_exit: true, ..Default::default() }; o.env.insert("TERM".into(), "xterm-256color".into()); o.env.insert("COLORTERM".into(), "truecolor".into());
        #[cfg(windows)] { o.escape_args = shell.is != Is::Cmd; }
        let pty = tty::new(&o, win, 0).map_err(|e| format!("{} wouldn't start: {e}", shell.name))?; let grid = Arc::new(FairMutex::new(Grid::new(Config { scrolling_history: 10_000, ..Default::default() }, &size, ear.clone())));
        let l = EventLoop::new(grid.clone(), ear.clone(), pty, o.drain_on_exit, false).map_err(|e| format!("{} wouldn't start: {e}", shell.name))?; let tx = l.channel(); ear.back.set(tx.clone()).ok(); l.spawn(); Ok(Self { shell, grid, tx, ear })
    }
    /// Whether anything's changed since this was last asked.
    pub fn fresh(&self) -> bool { self.ear.fresh.swap(false, Ordering::AcqRel) }
    pub fn ended(&self) -> bool { self.ear.heard.lock().unwrap().ended }
    /// The subscription Azure PowerShell is on in here, if it's been used.
    pub fn context(&self) -> Option<String> { self.ear.heard.lock().unwrap().title.strip_prefix("runecloud|").filter(|s| !s.is_empty()).map(String::from) }
    pub fn resize(&self, cols: usize, rows: usize, cell: (u16, u16)) { let w = WindowSize { num_lines: rows.max(3) as u16, num_cols: cols.max(20) as u16, cell_width: cell.0, cell_height: cell.1 }; { let mut s = self.ear.size.lock().unwrap(); if (s.num_lines, s.num_cols) == (w.num_lines, w.num_cols) { return; } *s = w; } self.tx.send(Msg::Resize(w)).ok(); self.grid.lock().resize(Size { cols: w.num_cols as usize, rows: w.num_lines as usize }); self.ear.fresh.store(true, Ordering::Release); }
    /// Keys the person pressed.
    pub fn press(&self, b: Vec<u8>) { { let mut g = self.grid.lock(); g.scroll_display(Scroll::Bottom); g.selection = None; } self.tx.send(Msg::Input(Cow::Owned(b))).ok(); }
    pub fn keys(&self, key: &str, typed: Option<&str>, ctrl: bool, alt: bool, shift: bool) -> bool { let app = self.grid.lock().mode().contains(TermMode::APP_CURSOR); match bytes(key, typed, ctrl, alt, shift, app) { Some(b) => { self.press(b); true } None => false } }
    /// Puts text on the prompt, for the person to read and run.
    pub fn put(&self, text: &str) -> Result<(), String> { self.lay(text, false) }
    /// The same, in place of whatever was waiting there. Two commands run together could do anything.
    pub fn instead(&self, text: &str) -> Result<(), String> { self.lay(text, true) }
    fn lay(&self, text: &str, alone: bool) -> Result<(), String> { let paste = self.grid.lock().mode().contains(TermMode::BRACKETED_PASTE); let mut b = if !alone { vec![] } else if self.shell.is == Is::Bash { b"\x05\x15".to_vec() } else { ESCAPE.as_bytes().to_vec() }; b.extend(laid(text, self.shell.is, paste)?); self.press(b); Ok(()) }
    pub fn scroll(&self, lines: i32) { let mut g = self.grid.lock(); if g.mode().contains(TermMode::ALT_SCREEN) { drop(g); self.press((if lines > 0 { "\x1b[A" } else { "\x1b[B" }).repeat(lines.unsigned_abs() as usize).into_bytes()); return; } g.scroll_display(Scroll::Delta(lines)); drop(g); self.ear.fresh.store(true, Ordering::Release); }
    fn at(&self, g: &Grid<Ear>, row: usize, col: f32) -> (Point, Side) { let c = (col.max(0.) as usize).min(g.columns() - 1); (Point::new(Line(row.min(g.screen_lines() - 1) as i32 - g.grid().display_offset() as i32), Column(c)), if col.fract() > 0.5 { Side::Right } else { Side::Left }) }
    /// Starts picking out text, by letter, word or line.
    pub fn mark(&self, row: usize, col: f32, clicks: usize) { let mut g = self.grid.lock(); let (p, s) = self.at(&g, row, col); let k = match clicks { 1 => SelectionType::Simple, 2 => SelectionType::Semantic, _ => SelectionType::Lines }; g.selection = Some(Selection::new(k, p, s)); self.ear.fresh.store(true, Ordering::Release); }
    pub fn drag(&self, row: usize, col: f32) { let mut g = self.grid.lock(); let (p, s) = self.at(&g, row, col); if let Some(x) = &mut g.selection { x.update(p, s); } self.ear.fresh.store(true, Ordering::Release); }
    pub fn marked(&self) -> Option<String> { self.grid.lock().selection_to_string().filter(|s| !s.is_empty()) }
    pub fn unmark(&self) { self.grid.lock().selection = None; self.ear.fresh.store(true, Ordering::Release); }
    pub fn text(&self) -> String { self.screen().rows.iter().map(|r| { let mut l = String::new(); for s in r { while l.chars().count() < s.col { l.push(' '); } l += &s.text; } l.trim_end().to_string() }).collect::<Vec<_>>().join("\n") }
    pub fn screen(&self) -> Screen {
        let g = self.grid.lock(); let c = g.renderable_content(); let off = c.display_offset; let mut o = Screen { rows: vec![vec![]; g.screen_lines()], cursor: None, back: (off, g.grid().history_size()) }; let sel = c.selection;
        for x in c.display_iter { let r = x.point.line.0 + off as i32; if r < 0 || r as usize >= o.rows.len() { continue; } let f = x.cell.flags; if f.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) { continue; }
            let (mut fg, mut bg) = (tint(x.cell.fg, f.contains(Flags::DIM)).unwrap_or(TEXT), tint(x.cell.bg, false)); if f.contains(Flags::INVERSE) { (fg, bg) = (bg.unwrap_or(DARK), Some(fg)); } if sel.is_some_and(|s| s.contains_cell(&x, c.cursor.point, c.cursor.shape)) { bg = Some(0x1f4d7a); } if f.contains(Flags::HIDDEN) { fg = bg.unwrap_or(DARK); }
            let ch = if x.cell.c == '\t' || x.cell.c == '\0' { ' ' } else { x.cell.c }; let wide = f.contains(Flags::WIDE_CHAR); let (bold, italic, under) = (f.contains(Flags::BOLD), f.contains(Flags::ITALIC), f.intersects(Flags::ALL_UNDERLINES)); let row = &mut o.rows[r as usize]; let col = x.point.column.0;
            if let Some(l) = row.last_mut().filter(|l| !wide && l.cells == l.text.chars().count() && l.col + l.cells == col && (l.fg, l.bg, l.bold, l.italic, l.under) == (fg, bg, bold, italic, under)) { l.text.push(ch); l.cells += 1; } else { row.push(Span { col, cells: if wide { 2 } else { 1 }, text: ch.to_string(), fg, bg, bold, italic, under }); }
            if let Some(z) = x.cell.zerowidth() { let l = row.last_mut().unwrap(); l.text.extend(z); } }
        for r in &mut o.rows { while r.last().is_some_and(|s| s.bg.is_none() && !s.under && s.text.trim().is_empty()) { r.pop(); } }
        let p = c.cursor.point; let r = p.line.0 + off as i32; if c.cursor.shape != CursorShape::Hidden && r >= 0 && (r as usize) < o.rows.len() { o.cursor = Some((r as usize, p.column.0, c.cursor.shape == CursorShape::Block)); } o
    }
}
const TEXT: u32 = 0xe6edf5; const DARK: u32 = 0x0b1018;
const COLORS: [u32; 16] = [0x3b4654, 0xff5d6c, 0x3ddc84, 0xffb86b, 0x4aa8ff, 0xc792ea, 0x3fd0e0, 0xc9d4e0, 0x6b7a8d, 0xff8a95, 0x7ff0ae, 0xffd49a, 0x8cc8ff, 0xddb6f5, 0x86e6f0, 0xffffff];
fn tint(c: Color, dim: bool) -> Option<u32> {
    let v = match c { Color::Spec(r) => (r.r as u32) << 16 | (r.g as u32) << 8 | r.b as u32, Color::Indexed(i) => match i { 0..=15 => COLORS[i as usize], 16..=231 => { let n = i as u32 - 16; let s = |x: u32| if x == 0 { 0 } else { 55 + x * 40 }; s(n / 36) << 16 | s(n / 6 % 6) << 8 | s(n % 6) } _ => { let g = 8 + (i as u32 - 232) * 10; g << 16 | g << 8 | g } }, Color::Named(n) => match n { NamedColor::Background => return None, NamedColor::Foreground | NamedColor::BrightForeground | NamedColor::Cursor => TEXT, NamedColor::DimForeground => 0x9aa7b5, n => { let i = n as usize; if i < 16 { COLORS[i] } else { COLORS[(i - NamedColor::DimBlack as usize).min(7)] } } } };
    Some(if dim { let h = |s: u32| ((v >> s & 255) * 2 / 3) << s; h(16) | h(8) | h(0) } else { v })
}

/// What a key sends. None if it isn't for the terminal.
pub fn bytes(key: &str, typed: Option<&str>, ctrl: bool, alt: bool, shift: bool, app: bool) -> Option<Vec<u8>> {
    let m = 1 + u8::from(shift) + 2 * u8::from(alt) + 4 * u8::from(ctrl); let csi = |c: char| if m > 1 { format!("\x1b[1;{m}{c}") } else if app { format!("\x1bO{c}") } else { format!("\x1b[{c}") }; let tilde = |n: u8| if m > 1 { format!("\x1b[{n};{m}~") } else { format!("\x1b[{n}~") };
    let s = match key { "enter" => if shift && !ctrl { ADD_LINE.into() } else { "\r".into() }, "tab" => if shift { "\x1b[Z".into() } else { "\t".into() }, "backspace" => if ctrl { "\x17".into() } else { "\x7f".into() }, "escape" => ESCAPE.into(), "space" if ctrl => "\0".into(), "up" => csi('A'), "down" => csi('B'), "right" => csi('C'), "left" => csi('D'), "home" => csi('H'), "end" => csi('F'), "insert" => tilde(2), "delete" => tilde(3), "pageup" => tilde(5), "pagedown" => tilde(6),
        "f1" | "f2" | "f3" | "f4" => { let c = (b'P' + key.as_bytes()[1] - b'1') as char; if m > 1 { format!("\x1b[1;{m}{c}") } else { format!("\x1bO{c}") } } "f5" => tilde(15), "f6" => tilde(17), "f7" => tilde(18), "f8" => tilde(19), "f9" => tilde(20), "f10" => tilde(21), "f11" => tilde(23), "f12" => tilde(24),
        k if ctrl && !alt && k.len() == 1 => { let c = k.as_bytes()[0].to_ascii_lowercase(); match c { b'a'..=b'z' => ((c - b'a' + 1) as char).to_string(), b'[' => "\x1b".into(), b'\\' => "\x1c".into(), b']' => "\x1d".into(), _ => return None } }
        // With AltGr, Windows says both are down, and what was typed is what counts.
        _ => { let t = typed.filter(|t| !t.is_empty() && !t.chars().any(char::is_control))?; if alt && !ctrl { format!("\x1b{t}") } else { t.to_string() } } }; Some(s.into_bytes())
}
/// Shift and Enter, the way Windows' own terminal says it. PowerShell starts a new line without running anything.
const ADD_LINE: &str = "\x1b[13;28;13;1;16;1_\x1b[13;28;13;0;16;1_";
/// Escape on its own can be the start of something longer, so Windows is told outright.
const ESCAPE: &str = if cfg!(windows) { "\x1b[27;1;27;1;0;1_\x1b[27;1;27;0;0;1_" } else { "\x1b" };
/// Text ready to go on a prompt. Nothing in it can press Enter, finish a word or steer the terminal.
fn laid(text: &str, is: Is, paste: bool) -> Result<Vec<u8>, String> {
    let t = text.replace("\r\n", "\n").replace('\r', "\n").replace('\t', "    "); let t: String = t.chars().filter(|c| *c == '\n' || !c.is_control()).collect(); let t = t.trim_end().trim_start_matches('\n'); if t.is_empty() { return Err("There's nothing to put there.".into()); } if t.len() > 60_000 { return Err("That's too long for a prompt. Save it as a file and run that.".into()); }
    if !t.contains('\n') { return Ok(t.as_bytes().to_vec()); }
    match is { Is::Power if cfg!(windows) => Ok(t.replace('\n', ADD_LINE).into_bytes()), _ if paste => Ok(format!("\x1b[200~{t}\x1b[201~").into_bytes()), Is::Cmd => Err("Command Prompt would run each line as it arrives. Use a PowerShell terminal for this.".into()), _ => Err("This shell would run each line as it arrives, so nothing was put there.".into()) }
}

/// What the Azure CLI is set to. Every program on this PC that uses it shares this.
#[derive(Debug, Clone, Default, PartialEq)] pub struct Cli { pub sub: String, pub id: String, pub who: String, pub tenant: String }
pub fn cli() -> Option<Cli> { let d = std::env::var_os("AZURE_CONFIG_DIR").map(PathBuf::from).or_else(|| Some(PathBuf::from(std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })?).join(".azure")))?; profile(&std::fs::read_to_string(d.join("azureProfile.json")).ok()?) }
fn profile(s: &str) -> Option<Cli> { let v: Value = serde_json::from_str(s.trim_start_matches('\u{feff}')).ok()?; let x = v["subscriptions"].as_array()?.iter().find(|x| x["isDefault"] == true)?; let t = |v: &Value| v.as_str().unwrap_or("").to_string(); Some(Cli { sub: t(&x["name"]), id: t(&x["id"]).to_lowercase(), who: t(&x["user"]["name"]), tenant: t(&x["tenantId"]) }) }
/// Sets it, for the whole PC. It's a setting on this PC, and changes nothing in Azure.
pub fn switch(id: &str) -> Result<(), String> { if id.len() != 36 || !id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') { return Err("That isn't a subscription.".into()); } let o = tools::command(Kind::Azure).ok_or(crate::azure::NO_CLI)?.args(["account", "set", "--subscription", id]).output().map_err(|e| e.to_string())?; if o.status.success() && cli().is_some_and(|c| c.id == id) { Ok(()) } else { Err(String::from_utf8_lossy(&o.stderr).lines().next().filter(|l| !l.trim().is_empty()).unwrap_or("The Azure CLI didn't switch.").into()) } }
/// Whether a name says it's production. Nonprod and preprod don't.
pub fn production(name: &str) -> bool { let n = name.to_lowercase(); let w: Vec<&str> = n.split(|c: char| !c.is_alphanumeric()).collect(); w.iter().enumerate().any(|(i, x)| ["prod", "prd", "production", "live"].contains(x) && (i == 0 || !["non", "pre", "not"].contains(&w[i - 1]))) }

/// Commands for one thing, ready to go on a prompt. All of them only look.
pub fn offers(x: &Thing, is: Is) -> Vec<(&'static str, String)> {
    let id = if x.real.is_empty() { &x.id } else { &x.real }; let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "-_./() ".contains(c)); if !ok(id) || !ok(&x.name) || !ok(&x.group) { return vec![]; } let ps = is == Is::Power; let q = |s: &str| if is == Is::Cmd { format!("\"{s}\"") } else { format!("'{s}'") }; let (i, n, g) = (q(id), q(&x.name), q(&x.group)); let on = format!(" --subscription {}", q(&x.sub)); if !ok(&x.sub) { return vec![]; } let mut o = vec![];
    o.push(("Show everything about it", format!("az resource show --ids {i}"))); if ps { o.push(("Show it with Azure PowerShell", format!("Get-AzResource -ResourceId {i} -ExpandProperties | Format-List"))); }
    match x.kind.as_str() {
        "microsoft.compute/virtualmachines" => { o.push(("Is it running?", format!("az vm get-instance-view --ids {i} --query \"instanceView.statuses[].displayStatus\" -o tsv"))); o.push(("Its addresses", format!("az vm list-ip-addresses --ids {i} -o table"))); }
        "microsoft.network/networkinterfaces" => { o.push(("Which routes it really uses", format!("az network nic show-effective-route-table --ids {i} -o table"))); o.push(("Which rules it really has", format!("az network nic list-effective-nsg --ids {i}"))); }
        "microsoft.network/virtualnetworks" => { o.push(("Its subnets", format!("az network vnet subnet list -g {g} --vnet-name {n} --query \"[].{{name:name, range:addressPrefix}}\" -o table"))); o.push(("Its peerings", format!("az network vnet peering list -g {g} --vnet-name {n} -o table"))); }
        "microsoft.network/networksecuritygroups" => o.push(("Its rules", format!("az network nsg rule list -g {g} --nsg-name {n} -o table"))),
        "microsoft.keyvault/vaults" => o.push(("Its secrets, by name only", format!("az keyvault secret list --vault-name {n} --query \"[].{{name:name, ends:attributes.expires}}\" -o table"))),
        "microsoft.storage/storageaccounts" => o.push(("Who can reach it", format!("az storage account show --ids {i} --query \"{{public:allowBlobPublicAccess, network:publicNetworkAccess, rules:networkRuleSet}}\""))),
        "microsoft.sql/servers" => o.push(("Its databases", format!("az sql db list -g {g} -s {n} -o table"))), "microsoft.web/sites" => o.push(("Its state and address", format!("az webapp show --ids {i} --query \"{{state:state, address:defaultHostName}}\""))), _ => {} }
    o.push(("Who can do what on it", format!("az role assignment list --scope {i} --include-inherited -o table")));
    // Whichever subscription the Azure CLI is on, these ask about the right one.
    for (_, c) in &mut o { if c.starts_with("az ") { *c += &on; } } o
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn nothing_put_there_can_run() {
        let t = "Get-AzVM\r\nRestart-AzVM\r\n\r\n"; let p = String::from_utf8(laid(t, Is::Power, true).unwrap()).unwrap(); assert!(!p.contains('\r') && (!cfg!(windows) || !p.contains('\n')), "{p:?}"); let evil = "ls\x1b[201~\rrm x\x03\x04\x15\x00\u{85}\u{9b}A"; for is in [Is::Power, Is::Cmd, Is::Bash] { for paste in [true, false] { if let Ok(b) = laid(evil, is, paste) { let s = String::from_utf8(b).unwrap(); let s = s.replace(ADD_LINE, "").replace("\x1b[200~", "").replacen("\x1b[201~", "", 1); assert!(!s.contains(|c: char| c.is_control() && c != '\n'), "{s:?}"); } } }
        assert!(laid("a\nb", Is::Cmd, false).unwrap_err().contains("each line")); assert!(laid("a\nb", Is::Bash, false).is_err()); assert_eq!(laid("  a\tb \n", Is::Cmd, false).unwrap(), b"  a    b"); assert!(laid("\n\n", Is::Power, false).is_err());
    }
    #[test] fn keys() { let k = |k: &str, t: Option<&str>, c, a, s| bytes(k, t, c, a, s, false).map(|b| String::from_utf8(b).unwrap()); assert_eq!(k("a", Some("a"), false, false, false).unwrap(), "a"); assert_eq!(k("c", None, true, false, false).unwrap(), "\x03"); assert_eq!(k("q", Some("@"), true, true, false).unwrap(), "@"); assert_eq!(k("up", None, false, false, false).unwrap(), "\x1b[A"); assert_eq!(k("left", None, true, false, false).unwrap(), "\x1b[1;5D"); assert_eq!(k("f2", None, false, false, false).unwrap(), "\x1bOQ"); assert_eq!(k("f12", None, false, false, false).unwrap(), "\x1b[24~"); assert_eq!(k("shift", None, false, false, true), None); assert_eq!(k("enter", Some("\n"), false, false, false).unwrap(), "\r"); }
    #[test] fn which_subscription() { let c = profile("\u{feff}{\"subscriptions\":[{\"id\":\"A\",\"name\":\"one\",\"isDefault\":false},{\"id\":\"B\",\"name\":\"two\",\"isDefault\":true,\"tenantId\":\"t\",\"user\":{\"name\":\"me\"}}]}").unwrap(); assert_eq!((c.sub.as_str(), c.id.as_str(), c.who.as_str()), ("two", "b", "me")); assert!(profile("{}").is_none()); for n in ["sub-hub-prod-001", "Production", "PRD West", "prod"] { assert!(production(n), "{n}"); } for n in ["sub-payroll-nonprod-001", "non-prod", "pre prod", "product team", "dev"] { assert!(!production(n), "{n}"); } }
    #[test] fn ready_made() { let x = Thing { id: "/subscriptions/a/resourcegroups/g/providers/microsoft.compute/virtualmachines/vm".into(), name: "vm".into(), group: "g".into(), sub: "a".into(), kind: "microsoft.compute/virtualmachines".into(), ..Default::default() }; for is in [Is::Power, Is::Cmd, Is::Bash] { let o = offers(&x, is); assert!(o.len() >= 4); assert!(o.iter().all(|c| !c.1.starts_with("az ") || c.1.ends_with(if is == Is::Cmd { "--subscription \"a\"" } else { "--subscription 'a'" }))); assert!(o.iter().all(|c| [" show", " list", "Get-", " get-"].iter().any(|w| c.1.contains(w)) && ![" delete", " set", " update", "Remove-", "Set-", " create"].iter().any(|w| c.1.contains(w))), "{o:?}"); } assert!(offers(&Thing { name: "x'; rm".into(), ..x }, Is::Power).is_empty()); }
    #[cfg(unix)] #[test] fn a_real_shell() {
        let t = Term::open(shells().pop().unwrap(), 80, 12).unwrap(); let until = |w: &dyn Fn(&str) -> bool| { for _ in 0..200 { if w(&t.text()) { return true; } std::thread::sleep(std::time::Duration::from_millis(25)); } false }; assert!(until(&|s| s.contains("bash-")), "{}", t.text());
        t.put("echo one$((1+1))").unwrap(); assert!(until(&|s| s.contains("echo one$((1+1))"))); std::thread::sleep(std::time::Duration::from_millis(200)); assert!(!t.text().contains("one2"), "it ran by itself"); t.keys("enter", None, false, false, false); assert!(until(&|s| s.contains("one2")));
        t.put("rm -rf nothing-").unwrap(); t.instead("echo seven$((3+4))").unwrap(); assert!(until(&|s| s.contains("echo seven$((3+4))") && !s.contains("nothing-"))); t.keys("enter", None, false, false, false); assert!(until(&|s| s.contains("seven7")), "{}", t.text());
        // Several lines at once wait as well, where the shell can take them.
        t.put("echo three$((2+2))\necho four$((3+3))").unwrap(); assert!(until(&|s| s.contains("four$((3+3))"))); std::thread::sleep(std::time::Duration::from_millis(200)); assert!(!t.text().contains("three4") && !t.text().contains("four6"), "{}", t.text()); t.keys("enter", None, false, false, false); assert!(until(&|s| s.contains("four6")), "{}", t.text());
        t.press(b"printf '\\033[1;31mred\\033[0m \\033]0;runecloud|sub-x\\007'\r".to_vec()); assert!(until(&|_| t.context().as_deref() == Some("sub-x"))); assert!(t.screen().rows.iter().flatten().any(|s| s.bold && s.fg == COLORS[1] && s.text == "red")); t.resize(40, 6, (8, 16)); assert_eq!(t.screen().rows.len(), 6); t.mark(0, 0., 3); assert!(t.marked().is_some()); t.scroll(5); assert!(t.screen().back.0 > 0); t.press(b"exit\r".to_vec()); assert!(until(&|_| t.ended()));
    }
}
