//! Whether there's a newer RuneCloud. It asks GitHub for the list of releases and says nothing about who asks.
use crate::azure;
use serde_json::Value;

pub const HOME: &str = "https://api.github.com"; const REPO: &str = "crbartlett84/rune-systems";
pub const PAGE: &str = "https://github.com/crbartlett84/rune-systems/releases/";
#[derive(Debug, Clone, PartialEq)] pub struct Newer { pub version: String, pub page: String }
fn parts(s: &str) -> Option<[u32; 3]> { let mut p = s.split('.'); let o = [p.next()?.parse().ok()?, p.next()?.parse().ok()?, p.next()?.parse().ok()?]; p.next().is_none().then_some(o) }
/// The version in a release's own tag, such as runecloud-v1.2.3, or in the name of the file it offers. Other apps are in the same place.
fn version(r: &Value) -> Option<[u32; 3]> {
    let tag = r["tag_name"].as_str().unwrap_or("").to_lowercase(); tag.strip_prefix("runecloud-").and_then(|t| parts(t.trim_start_matches('v'))).or_else(|| r["assets"].as_array()?.iter().filter_map(|a| parts(a["name"].as_str()?.to_lowercase().strip_prefix("runecloud-windows-")?.strip_suffix(".zip")?)).max())
}
fn best(l: &Value, mine: &str) -> Option<Newer> { let me = parts(mine)?; l.as_array()?.iter().filter(|r| r["draft"] != true && r["prerelease"] != true).filter_map(|r| Some((version(r)?, r))).max_by_key(|r| r.0).filter(|r| r.0 > me).map(|(v, r)| Newer { version: format!("{}.{}.{}", v[0], v[1], v[2]), page: r["html_url"].as_str().filter(|u| u.starts_with(PAGE)).unwrap_or(PAGE).into() }) }
/// None when there's nothing newer. An error is for the log, and never for a window.
pub fn look(base: &str, mine: &str) -> Result<Option<Newer>, String> { let mut r = azure::agent().get(&format!("{base}/repos/{REPO}/releases?per_page=50")).header("accept", "application/vnd.github+json").call().map_err(|e| format!("GitHub couldn't be reached: {e}"))?; if r.status() != 200 { return Err(format!("GitHub answered with error {}.", r.status().as_u16())); } let v: Value = r.body_mut().with_config().limit(5 << 20).read_json().map_err(|_| "GitHub's answer made no sense.".to_string())?; Ok(best(&v, mine)) }
/// The Microsoft Store keeps its own copies up to date, and puts them in a folder of this name.
pub fn from_store() -> bool { #[cfg(windows)] if crate::store::family().is_some() { return true; } std::env::current_exe().is_ok_and(|p| p.components().any(|c| c.as_os_str().eq_ignore_ascii_case("WindowsApps"))) }

#[cfg(test)] mod tests {
    use super::*; use serde_json::json;
    #[test] fn only_a_newer_runecloud() {
        let r = |t: &str, f: &str| json!({ "tag_name": t, "html_url": format!("{PAGE}tag/{t}"), "assets": [{ "name": f }] }); let l = json!([r("v9", "RuneFlow-Windows-9.0.0.zip"), r("runecloud-v0.43.2", "x"), r("v12", "RuneCloud-Windows-0.100.0.zip"), r("runemill-v3.0.0", "")]); let b = best(&l, "0.43.0").unwrap(); assert_eq!((b.version.as_str(), b.page.ends_with("/tag/v12")), ("0.100.0", true)); assert_eq!(best(&l, "0.100.0"), None); assert_eq!(best(&l, "1.0.0"), None); assert_eq!(best(&json!([]), "0.1.0"), None); assert_eq!(best(&json!({ "message": "Not Found" }), "0.1.0"), None);
        for k in ["draft", "prerelease"] { let mut x = r("runecloud-v2.0.0", ""); x[k] = json!(true); assert_eq!(best(&json!([x]), "1.0.0"), None); } let mut x = r("runecloud-v2.0.0", ""); x["html_url"] = json!("https://elsewhere.example/"); assert_eq!(best(&json!([x]), "1.0.0").unwrap().page, PAGE); assert!(parts("1.2").is_none() && parts("1.2.3.4").is_none() && parts("1.2.x").is_none());
    }
}
