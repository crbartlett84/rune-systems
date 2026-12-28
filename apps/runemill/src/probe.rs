//! What is inside a file, from ffprobe.
use serde_json::Value;
use std::{path::Path, process::{Command, Stdio}};

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Kind { Video, Audio, Sub, #[default] Other }
#[derive(Clone, Debug, Default)]
pub struct Track { pub index: usize, pub kind: Kind, pub codec: String, pub lang: String, pub title: String, pub width: u32, pub height: u32, /** Width of a pixel over its height. */ pub shape: f64, pub fps: f64, pub ten_bit: bool, pub hdr: bool, pub interlaced: bool, pub channels: u32, pub bitrate: u64, pub default: bool, pub forced: bool, pub comment: bool, pub cover: bool, pub profile: String }
#[derive(Clone, Debug, Default)]
pub struct Media { pub seconds: f64, pub size: u64, pub bitrate: u64, pub tracks: Vec<Track> }
impl Media {
    pub fn video(&self) -> Option<&Track> { self.tracks.iter().find(|t| t.kind == Kind::Video && !t.cover) }
    pub fn audio(&self) -> impl Iterator<Item = &Track> { self.tracks.iter().filter(|t| t.kind == Kind::Audio) }
    pub fn subs(&self) -> impl Iterator<Item = &Track> { self.tracks.iter().filter(|t| t.kind == Kind::Sub) }
}
fn ratio(s: &str, by: char) -> f64 { s.split_once(by).and_then(|(a, b)| { let (a, b): (f64, f64) = (a.parse().ok()?, b.parse().ok()?); (b != 0. && a != 0.).then(|| a / b) }).unwrap_or(0.) }

pub fn read(v: &Value) -> Media {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string(); let num = |v: &Value| v.as_f64().or_else(|| v.as_str()?.parse().ok()).unwrap_or(0.);
    let mut m = Media { seconds: num(&v["format"]["duration"]), size: num(&v["format"]["size"]) as u64, bitrate: num(&v["format"]["bit_rate"]) as u64, tracks: vec![] };
    for s in v["streams"].as_array().into_iter().flatten() {
        let d = &s["disposition"]; let on = |k: &str| d[k].as_i64() == Some(1); let tag = |k: &str| { let t = &s["tags"]; let up = k.to_uppercase(); text(if t[k].is_null() { &t[up.as_str()] } else { &t[k] }) };
        let title = tag("title"); let low = title.to_lowercase(); let pix = text(&s["pix_fmt"]); let trc = text(&s["color_transfer"]); let field = text(&s["field_order"]);
        let mut bitrate = num(&s["bit_rate"]) as u64; if bitrate == 0 { bitrate = tag("BPS").parse().unwrap_or(0); }
        let avg = ratio(&text(&s["avg_frame_rate"]), '/'); let shape = ratio(&text(&s["sample_aspect_ratio"]), ':');
        m.tracks.push(Track { index: num(&s["index"]) as usize, kind: match s["codec_type"].as_str() { Some("video") => Kind::Video, Some("audio") => Kind::Audio, Some("subtitle") => Kind::Sub, _ => Kind::Other }, codec: text(&s["codec_name"]), lang: tag("language").to_lowercase(), width: num(&s["width"]) as u32, height: num(&s["height"]) as u32, shape: if shape > 0. { shape } else { 1. }, fps: if avg > 0. { avg } else { ratio(&text(&s["r_frame_rate"]), '/') }, ten_bit: pix.contains("10") || pix.contains("12"), hdr: trc == "smpte2084" || trc == "arib-std-b67", interlaced: matches!(&*field, "tt" | "bb" | "tb" | "bt"), channels: num(&s["channels"]) as u32, bitrate, default: on("default"), forced: on("forced") || low.contains("forced"), comment: on("comment") || on("visual_impaired") || ["commentary", "descriptive", "audio description"].iter().any(|w| low.contains(w)), cover: on("attached_pic") || matches!(s["codec_name"].as_str(), Some("mjpeg" | "png" | "bmp" | "gif")), profile: text(&s["profile"]), title });
    }
    m
}
pub fn look(p: &Path) -> Result<Media, String> {
    // "file:" stops a name such as "concat:x" or "-y" from meaning something to ffprobe.
    let o = Command::new("ffprobe").args(["-v", "error", "-protocol_whitelist", "file", "-print_format", "json", "-show_format", "-show_streams"]).arg(arg(p)).stdin(Stdio::null()).output().map_err(|e| format!("ffprobe couldn't start: {e}"))?;
    if !o.status.success() { let e = String::from_utf8_lossy(&o.stderr); return Err(format!("This file can't be read. It may be damaged or still copying. {}", e.lines().last().unwrap_or("").rsplit(": ").next().unwrap_or("")).trim().into()); }
    let m = read(&serde_json::from_slice(&o.stdout).map_err(|_| "ffprobe gave an answer RuneMill can't read.")?);
    if m.video().is_none() && m.audio().next().is_none() { return Err("There's no video or sound in this file.".into()); }
    Ok(m)
}
pub fn arg(p: &Path) -> std::ffi::OsString { let mut a = std::ffi::OsString::from("file:"); a.push(p); a }
