#![windows_subsystem = "windows"]
//! RuneHearth on the Windows desktop.
#[cfg(not(windows))] fn main() { eprintln!("This is the Windows app. In a browser, RuneHearth runs anywhere."); }
#[cfg(windows)] mod window;
#[cfg(windows)] fn main() { window::run() }
