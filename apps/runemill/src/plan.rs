//! Turns a file and a preset into an ffmpeg command, and says what it will do in plain words.
use crate::{preset::*, probe::*};
use serde::Serialize;

/// Which part of the PC does the converting.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, serde::Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Engine { Cpu, Nvidia, Intel, Vaapi }
#[derive(Clone, Debug, Default, Serialize)]
pub struct Plan { /** Before the input. */ #[serde(skip)] pub before: Vec<String>, #[serde(skip)] pub args: Vec<String>, pub words: Vec<String>, pub warnings: Vec<String>, /** The picture gets converted, which is the slow part. */ pub slow: bool, #[serde(skip)] pub tracks: usize }

fn height(h: u32) -> String { match h { 2160 => "4K".into(), h => format!("{h}p") } }
/// The name people use for a size. Wide films are shorter than their name says.
fn size_name(t: &Track) -> String { let w = (t.width as f64 * t.shape) as u32; match (w, t.height) { (w, h) if w > 2600 || h > 1500 => "4K".into(), (w, h) if w > 1400 || h > 800 => "1080p".into(), (w, h) if w > 1100 || h > 620 => "720p".into(), (_, h) => format!("{h}p") } }
fn codec(c: &str) -> &str { match c { "h264" => "H.264", "hevc" => "H.265", "av1" => "AV1", "mpeg2video" => "MPEG-2", "mpeg4" | "msmpeg4v3" => "DivX/Xvid", "vp9" => "VP9", "vc1" => "VC-1", "ac3" => "Dolby Digital", "eac3" => "Dolby Digital Plus", "truehd" => "Dolby TrueHD", "dts" => "DTS", "aac" => "AAC", "mp3" => "MP3", "flac" => "FLAC", "opus" => "Opus", x => x } }
fn sound(n: u32) -> String { match n { 1 => "mono".into(), 2 => "stereo".into(), 6 => "5.1".into(), 8 => "7.1".into(), n => format!("{n} channels") } }
fn plural(n: usize, w: &str) -> String { if n == 1 { format!("1 {w}") } else { format!("{n} {w}s") } }

pub fn plan(m: &Media, p: &Preset, e: Engine) -> Result<Plan, String> {
    let mut out = Plan::default(); let mut a: Vec<String> = vec![]; let mut push = |x: &[&str]| a.extend(x.iter().map(|s| s.to_string()));
    let mp4 = p.container == Box_::Mp4; let words = &mut out.words; let warn = &mut out.warnings;
    // Sound first: which tracks stay, and in what order.
    let all: Vec<&Track> = m.audio().collect(); let mut keep: Vec<&Track> = vec![]; let talk = |t: &&&Track| !t.comment || p.commentary;
    let useful: Vec<&Track> = { let v: Vec<&Track> = all.iter().filter(talk).copied().collect(); if v.is_empty() { all.clone() } else { v } };
    for l in &p.languages { let mut v: Vec<&Track> = useful.iter().copied().filter(|t| code(&t.lang).as_ref() == Some(l)).collect(); v.sort_by_key(|t| (t.comment, std::cmp::Reverse(t.default), std::cmp::Reverse(t.channels))); if p.one_each { v.truncate(1); } keep.extend(v); }
    if p.other_languages { for t in &useful { if !keep.iter().any(|k| k.index == t.index) && !(p.one_each && keep.iter().any(|k| code(&k.lang) == code(&t.lang))) { keep.push(t); } } }
    if keep.is_empty() && !all.is_empty() {
        // Never make a silent film. An unlabelled track is most likely the one wanted; failing that, the file's own first choice.
        let t = useful.iter().copied().find(|t| code(&t.lang).is_none()).or_else(|| useful.iter().copied().find(|t| t.default)).unwrap_or(useful[0]); keep.push(t);
        warn.push(if code(&t.lang).is_none() { "Its sound has no language label, so RuneMill keeps it.".into() } else { format!("There's no {} sound, so it keeps {} instead of coming out silent.", p.languages.first().map(|l| called(l)).unwrap_or_default(), called(&t.lang)) });
    }
    if all.is_empty() { warn.push("This file has no sound.".into()); }
    let subs: Vec<&Track> = m.subs().collect(); let mut stay: Vec<&Track> = match p.subs { Subs::None => vec![], Subs::All => subs.clone(), Subs::Some => p.languages.iter().flat_map(|l| subs.iter().copied().filter(move |t| code(&t.lang).as_ref() == Some(l))).collect() };
    if mp4 { let n = stay.len(); stay.retain(|t| matches!(&*t.codec, "subrip" | "ass" | "ssa" | "mov_text" | "webvtt" | "text")); if stay.len() < n { warn.push(format!("{} made of pictures can't go in an MP4, so {} left out. Pick MKV to keep them.", plural(n - stay.len(), "subtitle track"), if n - stay.len() == 1 { "it's" } else { "they're" })); } }

    // The picture.
    let mut want_audio_bits = 0u64;
    if let Some(v) = m.video() {
        push(&["-map", &format!("0:{}", v.index)]);
        let (w, h) = ((v.width as f64 * v.shape).round() as u32, v.height); let (bw, bh) = if p.max_height == 0 { (u32::MAX, u32::MAX) } else { (p.max_height * 16 / 9, p.max_height) }; let tall = h > w; let (bw, bh) = if tall { (bh, bw) } else { (bw, bh) };
        let shrink = w > bw || h > bh; let slow_down = p.max_fps > 0 && v.fps > p.max_fps as f64 + 0.5; let flat = p.simple || p.video == Video::H264; let (lose_hdr, lose_bits) = (v.hdr && flat, v.ten_bit && flat);
        let right = match p.video { Video::H264 => v.codec == "h264", Video::H265 => v.codec == "hevc", Video::Av1 => v.codec == "av1", Video::Copy => true };
        let cap = |h: u32| -> u64 { match h { 0..=576 => 3_000, 577..=720 => 5_000, 721..=1080 => 10_000, 1081..=1440 => 16_000, _ => 35_000 } }; let rate = if v.bitrate > 0 { v.bitrate } else { m.bitrate }; let heavy = p.simple && rate / 1000 > cap(h.min(w)) * 3 / 2;
        let fussy = p.simple && ["High 10", "High 4:2:2", "High 4:4:4"].iter().any(|x| v.profile.starts_with(x));
        let seconds = m.seconds.max(1.); let too_big = p.usb && m.size > 3_900_000_000;
        // MP4 only takes a few kinds of picture as they are.
        let fits = !mp4 || matches!(&*v.codec, "h264" | "hevc" | "av1" | "mpeg4" | "mpeg2video" | "vp9");
        let copy = p.video == Video::Copy && fits || p.video != Video::Copy && !p.always && right && !shrink && !slow_down && !lose_hdr && !lose_bits && !v.interlaced && !heavy && !fussy && !too_big;
        if copy {
            push(&["-c:v", "copy"]); if v.codec == "hevc" && mp4 { push(&["-tag:v", "hvc1"]); }
            words.push(if p.video == Video::Copy { format!("Picture stays as it is ({} {}).", size_name(v), codec(&v.codec)) } else { format!("Picture is already {} {}, so it's kept without losing quality.", size_name(v), codec(&v.codec)) });
        } else {
            let to = if p.video == Video::Copy { Video::H264 } else { p.video }; out.slow = true; let mut f: Vec<String> = vec![];
            if v.interlaced { f.push("bwdif=mode=send_frame:deint=interlaced".into()); }
            if slow_down { f.push(format!("fps={}", p.max_fps)); }
            if (v.shape - 1.).abs() > 0.01 { f.push("scale=trunc(iw*sar/2)*2:ih,setsar=1".into()); }
            let (nw, nh) = if shrink { let k = (bw as f64 / w as f64).min(bh as f64 / h as f64); ((w as f64 * k) as u32, (h as f64 * k) as u32) } else { (w, h) };
            if shrink { f.push(format!("scale={bw}:{bh}:force_original_aspect_ratio=decrease:force_divisible_by=2:flags=lanczos,setsar=1")); } else if w % 2 == 1 || h % 2 == 1 { f.push("crop=trunc(iw/2)*2:trunc(ih/2)*2".into()); }
            let deep = v.ten_bit && !flat;
            if lose_hdr { f.push("zscale=t=linear:npl=100,format=gbrpf32le,zscale=p=bt709,tonemap=tonemap=hable:desat=0,zscale=t=bt709:m=bt709:r=tv".into()); }
            f.push(match e { Engine::Cpu => if deep { "format=yuv420p10le" } else { "format=yuv420p" }, _ => if deep { "format=p010le" } else { "format=nv12" } }.into()); if e == Engine::Vaapi { f.push("hwupload".into()); }
            push(&["-vf", &f.join(",")]);
            let q = |s, b, x| match p.quality { Care::Small => s, Care::Balanced => b, Care::Best => x }; let short = nw.min(nh); let mut limit = cap(short) * match p.quality { Care::Small => 7, Care::Balanced => 10, Care::Best => 14 } / 10;
            let chans: u64 = keep.len() as u64; want_audio_bits = chans * p.audio_kbps as u64; let mut capped = p.simple;
            // A USB stick formatted the usual way can't hold a file over 4 GB, so a long film gets a lower ceiling.
            if p.usb { let room = (3_900_000_000. * 8. / 1000. / seconds) as u64; let room = room.saturating_sub(want_audio_bits + 60).max(300); if room < limit { limit = room; capped = true; warn.push("It's long, so the picture is held to a size that fits on a USB stick.".into()); } }
            let level = if p.simple { Some(if short <= 720 { "4.0" } else if short <= 1080 { "4.1" } else { "5.1" }) } else { None };
            match (e, to) {
                (Engine::Cpu, Video::H265) => push(&["-c:v", "libx265", "-preset", "medium", "-crf", q("28", "24", "21"), "-x265-params", "log-level=error"]),
                (Engine::Cpu, Video::Av1) => push(&["-c:v", "libsvtav1", "-preset", "7", "-crf", q("38", "32", "26")]),
                (Engine::Cpu, _) => push(&["-c:v", "libx264", "-preset", if p.quality == Care::Best { "slow" } else { "veryfast" }, "-crf", q("25", "22", "19"), "-profile:v", "high"]),
                (Engine::Nvidia, _) => push(&["-c:v", match to { Video::H265 => "hevc_nvenc", Video::Av1 => "av1_nvenc", _ => "h264_nvenc" }, "-preset", "p5", "-rc", "vbr", "-cq", q("30", "25", "21"), "-b:v", "0"]),
                (Engine::Intel, _) => push(&["-c:v", match to { Video::H265 => "hevc_qsv", Video::Av1 => "av1_qsv", _ => "h264_qsv" }, "-preset", "medium", "-global_quality", q("28", "24", "20")]),
                (Engine::Vaapi, _) => push(&["-c:v", match to { Video::H265 => "hevc_vaapi", Video::Av1 => "av1_vaapi", _ => "h264_vaapi" }, "-rc_mode", "CQP", "-qp", q("28", "24", "20")]),
            }
            // Holding a fixed quality and a ceiling at once isn't something VAAPI does, so there it aims for a rate.
            if capped { if e == Engine::Vaapi { let n = a.len(); a.truncate(n - 4); let mut push = |x: &[&str]| a.extend(x.iter().map(|s| s.to_string())); push(&["-b:v", &format!("{}k", limit * 6 / 10), "-maxrate", &format!("{limit}k"), "-bufsize", &format!("{}k", limit * 2)]); } else { a.extend(["-maxrate".into(), format!("{limit}k"), "-bufsize".into(), format!("{}k", limit * 2)]); } }
            let mut push = |x: &[&str]| a.extend(x.iter().map(|s| s.to_string()));
            if let Some(l) = level && to == Video::H264 { push(&["-level", l]); } if to == Video::H265 && mp4 { push(&["-tag:v", "hvc1"]); } if e == Engine::Vaapi { out.before.extend(["-vaapi_device".into(), "/dev/dri/renderD128".into()]); }
            let name = match to { Video::H265 => "H.265", Video::Av1 => "AV1", _ => "H.264" };
            words.push(if shrink { format!("Picture goes from {} to {}, as {name}.", size_name(v), height(p.max_height)) } else { format!("Picture stays {}, converted from {} to {name}.", size_name(v), codec(&v.codec)) });
            if lose_hdr { words.push("HDR colours become normal ones, so it won't look washed out.".into()); } if v.interlaced { words.push("The comb lines of old TV footage are smoothed away.".into()); } if slow_down { words.push(format!("{:.0} frames a second become {}.", v.fps, p.max_fps)); }
        }
    }
    let mut push = |x: &[&str]| a.extend(x.iter().map(|s| s.to_string())); let _ = want_audio_bits;
    for (i, t) in keep.iter().enumerate() {
        push(&["-map", &format!("0:{}", t.index)]); let ch = if p.channels == 0 { t.channels } else { t.channels.min(p.channels) }.max(1); let same = ch == t.channels;
        let fits = !mp4 || matches!(&*t.codec, "aac" | "ac3" | "eac3" | "mp3" | "alac"); let right = match p.audio { Audio::Copy => true, Audio::Aac => t.codec == "aac", Audio::Ac3 => t.codec == "ac3", Audio::Opus => t.codec == "opus" };
        if right && fits && same && !p.level { push(&[&format!("-c:a:{i}"), "copy"]); } else {
            let to = match p.audio { Audio::Copy => Audio::Aac, x => x }; let mut f: Vec<String> = vec![];
            // Mixing 5.1 down the usual way buries speech, which sits in the centre channel. Bring it forward.
            if ch == 2 && t.channels > 2 { f.push("aresample=ochl=stereo:clev=1.0:slev=0.5:lfe_mix_level=0".into()); }
            if p.level { f.push("loudnorm=I=-16:TP=-1.5:LRA=9".into()); } if p.level || t.channels > 2 { f.push("aresample=48000".into()); }
            push(&[&format!("-c:a:{i}"), match to { Audio::Ac3 => "ac3", Audio::Opus => "libopus", _ => "aac" }, &format!("-b:a:{i}"), &format!("{}k", if to == Audio::Aac && ch > 2 { p.audio_kbps.max(320) } else { p.audio_kbps }), &format!("-ac:a:{i}"), &ch.to_string()]); if !f.is_empty() { push(&[&format!("-filter:a:{i}"), &f.join(",")]); }
            // "DTS-HD 5.1" would no longer be true.
            push(&[&format!("-metadata:s:a:{i}"), "title="]);
        }
        push(&[&format!("-disposition:a:{i}"), if i == 0 { "default" } else { "0" }]);
    }
    if let Some(t) = keep.first() {
        let ch = if p.channels == 0 { t.channels } else { t.channels.min(p.channels) }; let mut s = format!("Sound: {}", called(&t.lang)); if ch != t.channels { s += &format!(", {} mixed down to {}", sound(t.channels), sound(ch)); } else { s += &format!(", {}", sound(ch)); } if keep.len() > 1 { s += &format!(". Then {}", keep[1..].iter().map(|t| called(&t.lang)).collect::<Vec<_>>().join(", ")); } words.push(s + ".");
        if p.level { words.push("Loud and quiet parts are evened out.".into()); } let gone = all.len() - keep.len(); if gone > 0 { let mut l: Vec<String> = all.iter().filter(|t| !keep.iter().any(|k| k.index == t.index)).map(|t| if t.comment { "commentary".into() } else { called(&t.lang) }).collect(); l.dedup(); let more = l.len().saturating_sub(5); l.truncate(5); words.push(format!("{} removed: {}{}.", plural(gone, "sound track"), l.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() })); }
    }
    for (i, t) in stay.iter().enumerate() { push(&["-map", &format!("0:{}", t.index), &format!("-c:s:{i}"), if mp4 { "mov_text" } else if t.codec == "mov_text" { "srt" } else { "copy" }, &format!("-disposition:s:{i}"), if t.forced { "default+forced" } else { "0" }]); }
    if !subs.is_empty() { words.push(match (stay.len(), subs.len() - stay.len()) { (0, n) => format!("{} removed.", plural(n, "subtitle track")), (k, 0) => format!("{} kept.", plural(k, "subtitle track")), (k, n) => format!("{} kept, {n} removed.", plural(k, "subtitle track")) }); if p.subs == Subs::None && subs.iter().any(|t| t.forced && code(&t.lang).is_some_and(|l| p.languages.contains(&l))) { warn.push("It has subtitles for the parts spoken in another language. Those go too.".into()); } }
    if a.iter().all(|x| x != "-map") { return Err("There's nothing in this file to keep.".into()); }
    let mut push = |x: &[&str]| a.extend(x.iter().map(|s| s.to_string())); push(&["-map_metadata", "0", "-map_chapters", if p.chapters { "0" } else { "-1" }, "-dn", "-max_muxing_queue_size", "4096"]); if mp4 { push(&["-movflags", "+faststart", "-f", "mp4"]); } else { push(&["-f", "matroska"]); }
    out.tracks = m.video().is_some() as usize + keep.len() + stay.len(); out.args = a; Ok(out)
}
/// A name any stick, phone or car can read.
pub fn plain_name(s: &str) -> String { let t: String = s.chars().map(|c| if c.is_control() || "<>:\"|?*\\".contains(c) { ' ' } else { c }).collect(); let t = t.split_whitespace().collect::<Vec<_>>().join(" "); let mut t = t.trim_end_matches(['.', ' ']).to_string(); while t.len() > 180 { t.pop(); } if t.is_empty() { "video".into() } else { t } }

#[cfg(test)]
mod tests {
    use super::*;
    fn film() -> Media { let v = Track { kind: Kind::Video, codec: "hevc".into(), width: 1920, height: 800, shape: 1., fps: 23.976, bitrate: 8_000_000, ..Default::default() }; let a = |index, lang: &str, channels, default| Track { index, kind: Kind::Audio, codec: "eac3".into(), lang: lang.into(), channels, default, ..Default::default() }; let s = |index, lang: &str, codec: &str| Track { index, kind: Kind::Sub, codec: codec.into(), lang: lang.into(), ..Default::default() }; Media { seconds: 6000., size: 7_000_000_000, bitrate: 9_000_000, tracks: vec![v, a(1, "spa", 6, true), a(2, "eng", 6, false), Track { title: "Director's Commentary".into(), comment: true, ..a(3, "eng", 2, false) }, a(4, "fre", 2, false), s(5, "eng", "subrip"), s(6, "eng", "hdmv_pgs_subtitle"), s(7, "spa", "subrip")] } }
    fn preset(id: &str) -> Preset { built_in().into_iter().find(|p| p.id == id).unwrap() }
    fn maps(p: &Plan) -> Vec<&str> { p.args.windows(2).filter(|w| w[0] == "-map").map(|w| &*w[1]).collect() }
    #[test] fn the_car() { let p = plan(&film(), &preset("car"), Engine::Cpu).unwrap(); assert_eq!(maps(&p), ["0:0", "0:2"]); let s = p.args.join(" "); assert!(s.contains("scale=1280:720") && s.contains("libx264") && s.contains("-ac:a:0 2") && s.contains("-map_chapters -1"), "{s}"); assert!(p.words.iter().any(|w| w == "3 sound tracks removed: Spanish, commentary, French."), "{:?}", p.words); assert!(p.words.contains(&"3 subtitle tracks removed.".into())); }
    #[test] fn english_comes_first_even_when_others_stay() { let mut q = preset("tv"); q.commentary = true; let p = plan(&film(), &q, Engine::Cpu).unwrap(); assert_eq!(maps(&p), ["0:0", "0:2", "0:3", "0:1", "0:4", "0:5", "0:6"]); assert!(p.args.join(" ").contains("-disposition:a:0 default")); }
    #[test] fn never_silent() { let mut m = film(); m.tracks.retain(|t| t.lang != "eng"); let p = plan(&m, &preset("car"), Engine::Cpu).unwrap(); assert_eq!(maps(&p), ["0:0", "0:1"]); assert!(p.warnings[0].contains("no English sound, so it keeps Spanish")); m.tracks[2].lang = "und".into(); let p = plan(&m, &preset("car"), Engine::Cpu).unwrap(); assert_eq!(maps(&p), ["0:0", "0:4"]); }
    #[test] fn leaves_a_good_picture_alone() { let mut m = film(); m.size = 900_000_000; let v = &mut m.tracks[0]; v.codec = "h264".into(); (v.width, v.height, v.bitrate) = (1280, 534, 2_000_000); let p = plan(&m, &preset("car"), Engine::Cpu).unwrap(); assert!(!p.slow && p.args.join(" ").contains("-c:v copy")); m.tracks[0].profile = "High 10".into(); m.tracks[0].ten_bit = true; assert!(plan(&m, &preset("car"), Engine::Cpu).unwrap().slow); }
    #[test] fn tidy_converts_nothing() { let p = plan(&film(), &preset("tidy"), Engine::Cpu).unwrap(); assert!(!p.slow); let s = p.args.join(" "); assert!(s.contains("-c:a:0 copy") && !s.contains("libx") && !s.contains("aac"), "{s}"); }
    #[test] fn a_long_film_still_fits_a_stick() { let mut m = film(); m.seconds = 4. * 3600.; let p = plan(&m, &preset("tv"), Engine::Cpu).unwrap(); let k = p.args.iter().position(|x| x == "-maxrate").unwrap(); let r: f64 = p.args[k + 1].trim_end_matches('k').parse().unwrap(); assert!((r + 3. * 448.) * 1000. / 8. * m.seconds < 4_294_967_295., "{r}"); }
    #[test] fn hdr_is_only_flattened_when_it_must_be() { let mut m = film(); m.tracks[0].hdr = true; m.tracks[0].ten_bit = true; assert!(plan(&m, &preset("car"), Engine::Cpu).unwrap().args.join(" ").contains("tonemap")); let mut q = preset("space"); q.always = true; let s = plan(&m, &q, Engine::Cpu).unwrap().args.join(" "); assert!(!s.contains("tonemap") && s.contains("yuv420p10le"), "{s}"); }
    #[test] fn languages_have_many_spellings() { for s in ["en", "ENG", "English", "en-US"] { assert_eq!(code(s).as_deref(), Some("eng")); } assert_eq!(code("fre"), code("fra")); assert_eq!(code("und"), None); assert_eq!(code("klingon"), None); }
    #[test] fn names_a_stick_can_take() { assert_eq!(plain_name("Who? What: \"Now\".. "), "Who What Now"); assert_eq!(plain_name("???"), "video"); }
}
