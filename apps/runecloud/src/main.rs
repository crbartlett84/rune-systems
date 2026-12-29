#![windows_subsystem = "windows"]
//! RuneCloud.
#[cfg(not(windows))] fn main() { eprintln!("The window is for Windows. runecloud-check runs anywhere."); }
#[cfg(windows)] mod window;
#[cfg(windows)] fn main() { window::run() }
