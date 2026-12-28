#![windows_subsystem = "windows"]
//! The RuneTrail window.
#[cfg(not(windows))] fn main() { eprintln!("RuneTrail runs on Windows."); }
#[cfg(windows)] mod window;
#[cfg(windows)] fn main() { window::run() }
