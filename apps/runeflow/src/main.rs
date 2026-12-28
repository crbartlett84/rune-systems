#![windows_subsystem = "windows"]
//! The RuneFlow window.
#[cfg(not(windows))] fn main() { eprintln!("RuneFlow runs on Windows."); }
#[cfg(windows)] mod window;
#[cfg(windows)] fn main() { window::run() }
