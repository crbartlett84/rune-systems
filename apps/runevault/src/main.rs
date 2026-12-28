#![windows_subsystem = "windows"]
//! The RuneVault window.
#[cfg(not(windows))] fn main() { eprintln!("RuneVault runs on Windows."); }
#[cfg(windows)] mod window;
#[cfg(windows)] fn main() { window::run() }
