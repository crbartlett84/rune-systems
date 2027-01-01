//! A made-up company to look around in. It's a RuneCloud of its own, started with `--demo`, so nothing it does can reach anything real:
//! web requests and connections only go to this PC, it starts no programs, and its settings are in a folder that's thrown away.
//! `every_way_out_is_guarded` below fails when something new gets around that.
use std::{net::SocketAddr, path::PathBuf, sync::OnceLock};

/// What's said where the real one would start a program.
pub const NO: &str = "This is the demo, and the demo doesn't run programs on your PC.";
static ON: OnceLock<()> = OnceLock::new();
/// For as long as this copy runs. There's no way back, and nothing else turns it on.
pub fn begin() { ON.set(()).ok(); }
/// Whether this copy is the demo.
pub fn on() -> bool { ON.get().is_some() }
/// Whether the made-up Azure answers. In a build that's driven by tests, a variable can ask for that too.
pub fn made_up() -> bool { on() || cfg!(feature = "drive") && std::env::var_os("RUNECLOUD_PRETEND").is_some() }
/// Which version of the made-up company it is.
pub fn scene() -> String { let asked = if cfg!(feature = "drive") { std::env::var("RUNECLOUD_PRETEND").unwrap_or_default() } else { String::new() }; if on() && matches!(asked.as_str(), "" | "none") { "across".into() } else { asked } }
pub fn folder() -> PathBuf { std::env::temp_dir().join("RuneCloud demo") }
/// Empties its folder and puts the sample plan there.
pub fn fresh() { let d = folder(); std::fs::remove_dir_all(&d).ok(); std::fs::create_dir_all(&d).ok(); std::fs::write(sample_plan(), include_str!("../tests/plans/azure.json")).ok(); }
pub fn sample_plan() -> PathBuf { folder().join("sample-plan.json") }
fn here(host: &str) -> bool { matches!(host, "127.0.0.1" | "localhost" | "[::1]" | "::1") }
fn far(to: &str) -> std::io::Error { std::io::Error::new(std::io::ErrorKind::PermissionDenied, format!("the demo doesn't connect to {to}")) }
/// Every web request passes here.
pub fn web(q: ureq::http::Request<ureq::SendBody<'_>>, next: ureq::middleware::MiddlewareNext<'_>) -> Result<ureq::http::Response<ureq::Body>, ureq::Error> { let h = q.uri().host().unwrap_or("").to_string(); if on() && !here(&h) { return Err(ureq::Error::Io(far(&h))); } next.handle(q) }
/// And every other connection.
pub fn dial(a: &SocketAddr, wait: std::time::Duration) -> std::io::Result<std::net::TcpStream> { if on() && !a.ip().is_loopback() { return Err(far(&a.to_string())); } std::net::TcpStream::connect_timeout(a, wait) }
/// Pages worth opening from the demo. The made-up company's own lead nowhere.
pub fn leads_somewhere(url: &str) -> bool { ["https://learn.microsoft.com/", "https://aka.ms/", "https://developer.hashicorp.com/", "https://opentofu.org/", "https://cli.github.com/", "https://github.com/crbartlett84/"].iter().any(|p| url.starts_with(p)) }

#[cfg(test)] mod tests {
    use super::*;
    /// The calls that leave the app, and the only files each may be in. Where it's there, it has its guard with it.
    #[test] fn every_way_out_is_guarded() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"); let mut seen = 0; for f in std::fs::read_dir(d).unwrap() {
            let f = f.unwrap().path(); let n = f.file_name().unwrap().to_string_lossy().into_owned(); if !n.ends_with(".rs") || n.starts_with("pretend") || n == "demo.rs" { continue; } let t = std::fs::read_to_string(&f).unwrap();
            for (k, l) in t.lines().enumerate() {
                let at = format!("{n}:{}", k + 1); let count = |w: &str| l.matches(w).count();
                assert!(count("TcpStream::connect") == 0, "{at} connects without demo::dial"); if n != "window.rs" { assert!(count(".open_url(") == 0, "{at} opens a page without browse()"); }
                if count("Agent::config_builder()") > 0 { assert_eq!(count("Agent::config_builder()"), count(".middleware(crate::demo::web)"), "{at} makes web requests without demo::web"); seen += 1; } assert!(count("ureq::get(") + count("ureq::post(") + count("Agent::new") == 0, "{at} makes web requests without demo::web");
                // Programs are found with tools::find and tools::power_at, and both find nothing in the demo.
                if count("Command::new(") > 0 && !l.trim_start().starts_with("#[test]") && !l.trim_start().starts_with("//") { assert!(["find(", "power_at("].iter().any(|w| l.contains(w)) || ["tools.rs", "hyperv.rs", "script.rs"].contains(&n.as_str()) /* A copy of its own, and stopping one that's already running. */ || l.contains("\"--demo\"") || l.contains("Command::new(\"kill\")"), "{at} starts a program of its own accord"); }
                if count("tty::new(") > 0 { assert_eq!(n, "term.rs", "{at}"); }
            }
        } assert!(seen >= 2);
    }
    #[test] fn only_this_pc() { for (h, yes) in [("127.0.0.1", true), ("localhost", true), ("management.azure.com", false), ("127.0.0.1.example.com", false), ("", false)] { assert_eq!(here(h), yes, "{h}"); } assert!(!on()); assert!(leads_somewhere("https://learn.microsoft.com/azure/") && !leads_somewhere("https://portal.azure.com/") && !leads_somewhere("https://learn.microsoft.com.example/")); }
}
