//! How a file should come out.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Video { Copy, H264, H265, Av1 }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Audio { Copy, Aac, Ac3, Opus }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Subs { None, Some, All }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Box_ { Mp4, Mkv }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Care { Small, Balanced, Best }

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Preset {
    pub id: String, pub name: String, pub note: String, /** Came with RuneMill, so it can be copied but not changed. */ pub built_in: bool,
    pub container: Box_, pub video: Video, /** 0 leaves the size alone. */ pub max_height: u32, pub max_fps: u32, pub quality: Care, /** Plays on old and fussy players. */ pub simple: bool, /** Always convert, even a picture that already fits. */ pub always: bool,
    pub audio: Audio, /** 0 keeps every channel. */ pub channels: u32, pub audio_kbps: u32, /** In the order they should come out. */ pub languages: Vec<String>, pub other_languages: bool, pub one_each: bool, pub commentary: bool, pub level: bool,
    pub subs: Subs, pub chapters: bool, /** Names and sizes a USB stick can take. */ pub usb: bool,
}
impl Default for Preset { fn default() -> Self { Preset { id: String::new(), name: "New preset".into(), note: String::new(), built_in: false, container: Box_::Mkv, video: Video::H264, max_height: 1080, max_fps: 0, quality: Care::Balanced, simple: false, always: false, audio: Audio::Aac, channels: 0, audio_kbps: 160, languages: vec!["eng".into()], other_languages: true, one_each: false, commentary: false, level: false, subs: Subs::Some, chapters: true, usb: false } } }

pub fn built_in() -> Vec<Preset> {
    let p = |id: &str, name: &str, note: &str| Preset { id: id.into(), name: name.into(), note: note.into(), built_in: true, ..Default::default() };
    vec![
        Preset { container: Box_::Mp4, max_height: 720, max_fps: 30, simple: true, channels: 2, other_languages: false, one_each: true, level: true, subs: Subs::None, chapters: false, usb: true, ..p("car", "Car stereo", "720p, one stereo English track, no subtitles. Evens out loud and quiet, and fits a USB stick.") },
        Preset { container: Box_::Mp4, simple: true, channels: 2, other_languages: false, one_each: true, ..p("phone", "Phones and tablets", "1080p that plays anywhere, in stereo, with English subtitles you can turn on.") },
        Preset { container: Box_::Mkv, simple: true, audio: Audio::Ac3, channels: 6, audio_kbps: 448, usb: true, ..p("tv", "TV from a USB stick", "1080p with surround sound most TVs understand.") },
        Preset { video: Video::H265, max_height: 0, audio: Audio::Copy, subs: Subs::All, ..p("space", "Save space", "H.265 at the same size, with every track kept. Often around half the size.") },
        Preset { video: Video::Copy, max_height: 0, audio: Audio::Copy, other_languages: false, ..p("tidy", "Just tidy the tracks", "Nothing is converted, so it takes seconds. English first, other languages gone.") },
    ]
}
impl Preset {
    pub fn check(&mut self) -> Result<(), String> {
        self.name = self.name.trim().chars().take(60).collect(); self.note = self.note.trim().chars().take(200).collect(); if self.name.is_empty() { return Err("Give the preset a name.".into()); }
        if ![0, 480, 576, 720, 1080, 1440, 2160].contains(&self.max_height) || ![0, 24, 25, 30, 50, 60].contains(&self.max_fps) || ![0, 2, 6].contains(&self.channels) { return Err("That isn't a size RuneMill knows.".into()); }
        self.audio_kbps = self.audio_kbps.clamp(64, 640); if self.audio == Audio::Ac3 && self.channels == 0 { self.channels = 6; }
        let mut l: Vec<String> = vec![]; for x in &self.languages { let c = code(x).ok_or_else(|| format!("\"{x}\" isn't a language RuneMill knows. Try its name in English, or a code such as eng."))?; if !l.contains(&c) { l.push(c); } } self.languages = l;
        if self.languages.is_empty() && !self.other_languages { return Err("Pick at least one language, or keep the others.".into()); } Ok(())
    }
}
/// Code used in files, its other spellings, and its name.
pub const LANGUAGES: [(&str, &[&str], &str); 40] = [("eng", &["en"], "English"), ("fra", &["fre", "fr"], "French"), ("spa", &["es"], "Spanish"), ("deu", &["ger", "de"], "German"), ("ita", &["it"], "Italian"), ("por", &["pt"], "Portuguese"), ("jpn", &["ja"], "Japanese"), ("kor", &["ko"], "Korean"), ("zho", &["chi", "zh"], "Chinese"), ("rus", &["ru"], "Russian"), ("hin", &["hi"], "Hindi"), ("pan", &["pa"], "Punjabi"), ("urd", &["ur"], "Urdu"), ("tam", &["ta"], "Tamil"), ("tel", &["te"], "Telugu"), ("ben", &["bn"], "Bengali"), ("ara", &["ar"], "Arabic"), ("fas", &["per", "fa"], "Persian"), ("tur", &["tr"], "Turkish"), ("ell", &["gre", "el"], "Greek"), ("heb", &["he", "iw"], "Hebrew"), ("nld", &["dut", "nl"], "Dutch"), ("swe", &["sv"], "Swedish"), ("nor", &["no", "nob", "nb"], "Norwegian"), ("dan", &["da"], "Danish"), ("fin", &["fi"], "Finnish"), ("isl", &["ice", "is"], "Icelandic"), ("pol", &["pl"], "Polish"), ("ces", &["cze", "cs"], "Czech"), ("slk", &["slo", "sk"], "Slovak"), ("hun", &["hu"], "Hungarian"), ("ron", &["rum", "ro"], "Romanian"), ("bul", &["bg"], "Bulgarian"), ("hrv", &["hr"], "Croatian"), ("srp", &["sr"], "Serbian"), ("ukr", &["uk"], "Ukrainian"), ("tha", &["th"], "Thai"), ("vie", &["vi"], "Vietnamese"), ("ind", &["id"], "Indonesian"), ("fil", &["tgl", "tl"], "Filipino")];
/// One spelling for a language, whatever the file or the person wrote.
pub fn code(s: &str) -> Option<String> { let s = s.trim().to_lowercase(); let s = s.split(['-', '_']).next().unwrap_or(""); LANGUAGES.iter().find(|l| l.0 == s || l.1.contains(&s) || l.2.to_lowercase() == s).map(|l| l.0.to_string()).or_else(|| (s.len() == 3 && s.bytes().all(|b| b.is_ascii_lowercase()) && s != "und").then(|| s.to_string())) }
pub fn called(c: &str) -> String { match code(c) { Some(c) => LANGUAGES.iter().find(|l| l.0 == c).map(|l| l.2.to_string()).unwrap_or(c), None => "unlabelled".into() } }
