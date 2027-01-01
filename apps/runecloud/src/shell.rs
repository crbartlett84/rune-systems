//! The icon by the clock, and keeping to one copy.
use std::{cell::RefCell, ptr::{null, null_mut}, sync::{Mutex, OnceLock, atomic::{AtomicIsize, AtomicU32, Ordering::SeqCst}, mpsc::{self, Receiver, Sender}}, thread};
use windows_sys::Win32::{Foundation::*, Media::Audio::*, System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW}, UI::{Shell::*, WindowsAndMessaging::*}};

/// What someone asked for outside the window.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask { Open, Check, Quit }
enum Do { Tip(String), End }

fn class() -> Vec<u16> { wide(if crate::demo::on() { "RuneCloudDemoTray" } else { "RuneCloudTray" }) } const TRAY: u32 = WM_APP + 1; const SHOW: u32 = WM_APP + 2; const WORK: u32 = WM_APP + 3; const KEYED: u32 = NIN_SELECT | 1;
static JOBS: Mutex<Vec<Do>> = Mutex::new(vec![]); static WINDOW: AtomicIsize = AtomicIsize::new(0); static AGAIN: AtomicU32 = AtomicU32::new(0); static ASKS: OnceLock<Sender<Ask>> = OnceLock::new();
struct State { tip: String, here: bool }
thread_local! { static STATE: RefCell<Option<State>> = const { RefCell::new(None) }; }
fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
fn put<const N: usize>(at: &mut [u16; N], s: &str) { let mut v: Vec<u16> = vec![]; for c in s.chars() { if v.len() + c.len_utf16() >= N { break; } v.extend(c.encode_utf16(&mut [0; 2]).iter()); } at.fill(0); at[..v.len()].copy_from_slice(&v); }

/// True for the first copy. A later one brings the first to the front and should stop.
/// Windows also looks for DLLs in the folder a program was started from, which may be wherever a plan file came from. The terminal's engine asks for one that usually isn't there, so a stranger's could be picked up.
pub fn only_trusted_dlls() { unsafe { windows_sys::Win32::System::LibraryLoader::SetDefaultDllDirectories(windows_sys::Win32::System::LibraryLoader::LOAD_LIBRARY_SEARCH_DEFAULT_DIRS); } }
pub fn only_one(show: bool) -> bool {
    unsafe {
        // Kept for as long as the app runs. Each settings folder is an app of its own.
        let own = if crate::demo::on() { "|demo".into() } else { std::env::var("RUNECLOUD_SETTINGS").unwrap_or_default().replace(['\\', '/'], "|") }; CreateMutexW(null(), 0, wide(&format!("Local\\RuneCloud{own}")).as_ptr()); if GetLastError() != ERROR_ALREADY_EXISTS { return true; }
        if show { let w = FindWindowW(class().as_ptr(), null()); if !w.is_null() { let mut pid = 0; GetWindowThreadProcessId(w, &mut pid); AllowSetForegroundWindow(pid); PostMessageW(w, SHOW, 0, 0); } } false
    }
}
/// Asks a console program to finish up, the way Ctrl+Break does. It has a console of its own that nobody can see, so this borrows it for a moment.
pub fn interrupt(pid: u32) -> bool { use windows_sys::Win32::System::Console::*; static ONE: Mutex<()> = Mutex::new(()); let _one = ONE.lock(); unsafe { FreeConsole(); if AttachConsole(pid) == 0 { return false; } let ok = GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, pid) != 0; FreeConsole(); ok } }
pub struct Tray(Receiver<Ask>);
impl Tray {
    pub fn start() -> Self {
        let (tx, rx) = mpsc::channel(); let (up, ready) = mpsc::channel(); thread::spawn(move || run(tx, up)); ready.recv().ok(); Self(rx)
    }
    fn job(&self, d: Do) { JOBS.lock().unwrap().push(d); let w = WINDOW.load(SeqCst); if w != 0 { unsafe { PostMessageW(w as HWND, WORK, 0, 0); } } }
    pub fn asked(&self) -> Option<Ask> { self.0.try_recv().ok() }
    /// What shows when the pointer rests on the icon.
    pub fn tip(&self, s: &str) { self.job(Do::Tip(s.into())) }
    pub fn end(&self) { self.job(Do::End) }
}
/// The app's own icon, at the size Windows uses for this.
fn picture(size: i32) -> HICON { unsafe { let n = GetSystemMetrics(size); LoadImageW(GetModuleHandleW(null()), 1 as _, IMAGE_ICON, n, n, 0) as _ } }
fn icon(w: HWND, s: &State, what: u32, flags: u32, fill: impl FnOnce(&mut NOTIFYICONDATAW)) -> bool {
    unsafe {
        let mut d: NOTIFYICONDATAW = std::mem::zeroed(); d.cbSize = size_of::<NOTIFYICONDATAW>() as u32; d.hWnd = w; d.uID = 1; d.uFlags = flags | NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP; d.uCallbackMessage = TRAY;
        d.hIcon = picture(SM_CXSMICON); put(&mut d.szTip, &s.tip); fill(&mut d); let ok = Shell_NotifyIconW(what, &d) != 0; if !d.hIcon.is_null() { DestroyIcon(d.hIcon); }
        if what == NIM_ADD && ok { d.Anonymous.uVersion = NOTIFYICON_VERSION_4; Shell_NotifyIconW(NIM_SETVERSION, &d); } ok
    }
}
fn run(tx: Sender<Ask>, up: Sender<()>) {
    unsafe {
        let c = class(); let m = GetModuleHandleW(null()); let mut wc: WNDCLASSW = std::mem::zeroed(); wc.lpfnWndProc = Some(proc); wc.hInstance = m; wc.lpszClassName = c.as_ptr(); RegisterClassW(&wc);
        ASKS.set(tx).ok(); AGAIN.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), SeqCst); let mut s = State { tip: "RuneCloud".into(), here: false };
        let w = CreateWindowExW(WS_EX_TOOLWINDOW, c.as_ptr(), c.as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), m, null()); if w.is_null() { return; }
        s.here = icon(w, &s, NIM_ADD, 0, |_| {}); STATE.with(|x| *x.borrow_mut() = Some(s)); WINDOW.store(w as isize, SeqCst); up.send(()).ok();
        // At sign-in the taskbar can take a while to appear.
        SetTimer(w, 1, 3000, None); let mut msg: MSG = std::mem::zeroed(); while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 { TranslateMessage(&msg); DispatchMessageW(&msg); }
    }
}
fn say(a: Ask) { if let Some(t) = ASKS.get() { t.send(a).ok(); } }
/// Windows can call back in while it's being talked to, so this never insists.
fn with(f: impl FnOnce(&mut State)) { STATE.with(|s| if let Ok(mut s) = s.try_borrow_mut() && let Some(s) = &mut *s { f(s); }) }
unsafe extern "system" fn proc(w: HWND, m: u32, a: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            TRAY => match (l & 0xffff) as u32 {
                // The first click opens it; the second of a double click finds it open already.
                NIN_SELECT | KEYED => say(Ask::Open),
                WM_CONTEXTMENU => {
                    let menu = CreatePopupMenu(); for (i, t) in [(1, "Open RuneCloud"), (2, "Check now"), (0, ""), (3, "Quit")] { if i == 0 { AppendMenuW(menu, MF_SEPARATOR, 0, null()); } else { AppendMenuW(menu, MF_STRING, i, wide(t).as_ptr()); } } SetMenuDefaultItem(menu, 1, 0);
                    let (x, y) = ((a & 0xffff) as i16 as i32, (a >> 16 & 0xffff) as i16 as i32); SetForegroundWindow(w); let n = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, 0, w, null()); PostMessageW(w, WM_NULL, 0, 0); DestroyMenu(menu); match n { 1 => say(Ask::Open), 2 => say(Ask::Check), 3 => say(Ask::Quit), _ => {} }
                }
                _ => {}
            },
            SHOW => say(Ask::Open),
            WM_TIMER => { let mut here = false; with(|s| { if !s.here { s.here = icon(w, s, NIM_ADD, 0, |_| {}); } here = s.here; }); if here { KillTimer(w, 1); } }
            WORK => { let jobs = std::mem::take(&mut *JOBS.lock().unwrap()); for j in jobs {
                match j {
                    Do::Tip(t) => with(|s| { s.tip = t; icon(w, s, NIM_MODIFY, 0, |_| {}); }),
                    Do::End => { with(|s| { icon(w, s, NIM_DELETE, 0, |_| {}); }); DestroyWindow(w); }
                }
            } }
            WM_DESTROY => PostQuitMessage(0),
            m if m != 0 && m == AGAIN.load(SeqCst) => with(|s| { s.here = icon(w, s, NIM_ADD, 0, |_| {}); if !s.here { SetTimer(w, 1, 3000, None); } }),
            _ => return DefWindowProcW(w, m, a, l),
        } 0
    }
}
/// Windows' own notification sound, unless someone is presenting, playing or has asked for quiet.
pub fn chime() { unsafe { let mut s = 0; if SHQueryUserNotificationState(&mut s) == 0 && s == QUNS_ACCEPTS_NOTIFICATIONS { PlaySoundW(wide("Notification.Default").as_ptr(), null_mut(), SND_ALIAS | SND_ASYNC | SND_NODEFAULT); } } }
/// Puts the app's window away, or back.
pub fn show(w: isize, on: bool) { unsafe { let w = w as HWND; if !on { ShowWindow(w, SW_HIDE); } else { ShowWindow(w, if IsIconic(w) != 0 { SW_RESTORE } else { SW_SHOW }); SetForegroundWindow(w); } } }
pub fn visible(w: isize) -> bool { unsafe { IsWindowVisible(w as HWND) != 0 && IsIconic(w as HWND) == 0 } }
