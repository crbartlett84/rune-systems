//! Everything but the window: talking to a RuneHearth server, words for what it says, and Windows' tray.
pub mod api;
pub mod words;
#[cfg(windows)] pub mod keep;
#[cfg(windows)] pub mod shell;
