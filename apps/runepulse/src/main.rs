#![windows_subsystem = "windows"]
//! The RunePulse window.
#[cfg(not(windows))] fn main() { eprintln!("RunePulse runs on Windows."); }
#[cfg(windows)] mod window;
#[cfg(windows)] fn main() { window::run() }
