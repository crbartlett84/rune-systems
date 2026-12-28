//! Which kind of log a file is, and how to split one entry into its parts.
use crate::stamp::{self, Stamp, Zone};

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord, Default)]
#[repr(u8)]
pub enum Level { #[default] None, Debug, Info, Warn, Error, Fatal }
impl Level {
    pub fn from_u8(n: u8) -> Level { [Level::None, Level::Debug, Level::Info, Level::Warn, Level::Error, Level::Fatal][n.min(5) as usize] }
    pub fn label(self) -> &'static str { match self { Level::None => "", Level::Debug => "Debug", Level::Info => "Info", Level::Warn => "Warning", Level::Error => "Error", Level::Fatal => "Critical" } }
}

#[derive(Clone, PartialEq, Debug)]
pub enum Format {
    CmTrace, /// Driver installs: sections, with a time only where each one starts.
    SetupApi, JsonLines, /// Which column holds the time, and the separator.
    Csv { time: Option<usize>, sep: u8 }, /// Web server access lines: NCSA or W3C.
    Access, W3c, Syslog, /// A time somewhere near the front of each entry, at one of these positions.
    Timed(Vec<usize>), Plain,
}
impl Format {
    pub fn name(&self) -> &'static str { match self { Format::CmTrace => "CMTrace", Format::SetupApi => "Windows setup", Format::JsonLines => "JSON lines", Format::Csv { .. } => "CSV", Format::Access => "Web access", Format::W3c => "W3C web server", Format::Syslog => "Syslog", Format::Timed(_) => "Timed text", Format::Plain => "Plain text" } }
}

/// What the first line of an entry tells us.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Head { pub time: Option<Stamp>, pub level: Level }

/// One entry, split for reading.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct Parts { pub component: String, pub message: String, pub extra: Vec<(String, String)> }

fn trim(s: &[u8]) -> &[u8] { let s = s.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(s); let a = s.iter().position(|c| !c.is_ascii_whitespace()).unwrap_or(s.len()); let b = s.iter().rposition(|c| !c.is_ascii_whitespace()).map_or(a, |i| i + 1); &s[a..b] }
fn find(h: &[u8], n: &[u8]) -> Option<usize> { memchr::memmem::find(h, n) }

fn word_level(w: &[u8]) -> Level {
    if w.len() > 13 || w.len() < 3 { return Level::None; }
    let mut b = [0u8; 13];
    for (i, c) in w.iter().enumerate() { b[i] = c.to_ascii_lowercase(); }
    match &b[..w.len()] {
        b"fatal" | b"critical" | b"crit" | b"panic" | b"emerg" | b"emergency" | b"alert" | b"ftl" => Level::Fatal,
        b"error" | b"err" | b"severe" | b"failure" | b"failed" | b"eror" => Level::Error,
        b"warning" | b"warn" | b"wrn" => Level::Warn,
        b"info" | b"information" | b"informational" | b"notice" | b"inf" | b"success" => Level::Info,
        b"debug" | b"trace" | b"verbose" | b"dbg" | b"trc" | b"vrb" | b"fine" | b"finer" => Level::Debug,
        _ => Level::None,
    }
}
fn letter_level(c: u8) -> Level { match c { b'F' | b'C' => Level::Fatal, b'E' => Level::Error, b'W' => Level::Warn, b'I' | b'N' => Level::Info, b'D' | b'V' | b'T' => Level::Debug, _ => Level::None } }

/// The level a line states near its front, and where that word ends.
fn stated_level(s: &[u8]) -> Option<(Level, usize)> {
    let (mut i, mut words) = (0, 0);
    while i < s.len() && words < 6 && i < 160 {
        let bracket = matches!(s[i], b'[' | b'(' | b'<' | b'|');
        if !s[i].is_ascii_alphanumeric() { i += 1; if !bracket { continue; } }
        let from = i;
        while i < s.len() && s[i].is_ascii_alphanumeric() { i += 1; }
        if i == from { continue; }
        words += 1;
        let w = &s[from..i];
        let next = s.get(i).copied().unwrap_or(b' ');
        // level=error
        if next == b'=' && (w.eq_ignore_ascii_case(b"level") || w.eq_ignore_ascii_case(b"lvl") || w.eq_ignore_ascii_case(b"severity")) { i += 1; words = 5; continue; }
        let l = if w.len() == 1 && bracket && matches!(next, b']' | b')' | b'>' | b'|') { letter_level(w[0]) } else if matches!(next, b' ' | b']' | b':' | b'|' | b')' | b'>' | b'\t' | b',' | b'"' | b'-' | b';') || i == s.len() { word_level(w) } else { Level::None };
        if l != Level::None { return Some((l, i)); }
    }
    None
}
/// For lines that state no level: the words people look for, minus the usual false alarms.
fn implied_level(s: &[u8]) -> Level {
    let s = &s[..s.len().min(600)];
    let mut best = Level::None;
    let mut i = 0;
    while i < s.len() {
        if !s[i].is_ascii_alphabetic() { i += 1; continue; }
        let from = i;
        while i < s.len() && s[i].is_ascii_alphabetic() { i += 1; }
        let w = &s[from..i];
        if w.len() < 4 || w.len() > 9 { continue; }
        let mut b = [0u8; 9];
        for (k, c) in w.iter().enumerate() { b[k] = c.to_ascii_lowercase(); }
        let l = match &b[..w.len()] { b"error" | b"errors" | b"failed" | b"failure" | b"fail" | b"exception" | b"fatal" => Level::Error, b"warning" | b"warnings" | b"warn" => Level::Warn, _ => continue };
        let before = trim(&s[..from]);
        let after = trim(&s[i..]);
        let zero = before.ends_with(b" 0") || before == b"0" || before.to_ascii_lowercase().ends_with(b"no") || before.to_ascii_lowercase().ends_with(b"without");
        let after = after.strip_prefix(b"s").unwrap_or(after);
        let after = trim(after.strip_prefix(b":").or(after.strip_prefix(b"=")).or(after.strip_prefix(b"code")).unwrap_or(after));
        let is_zero = |a: &[u8]| (a.starts_with(b"0") && !a.get(1).is_some_and(|c| c.is_ascii_alphanumeric() || *c == b'.')) || a.starts_with(b"0x0 ") || a == b"0x0" || a.starts_with(b"0x00000000");
        if !zero && !is_zero(after) && l > best { best = l; }
    }
    best
}
pub fn level_of(s: &[u8]) -> Level { stated_level(s).map_or_else(|| implied_level(s), |l| l.0) }

/// `name="value"` inside a CMTrace trailer.
fn attr<'a>(s: &'a [u8], name: &str) -> Option<&'a [u8]> { let at = find(s, format!("{name}=\"").as_bytes())? + name.len() + 2; let end = s[at..].iter().position(|c| *c == b'"')?; Some(&s[at..at + end]) }

fn cm_time(date: &[u8], time: &[u8]) -> Option<Stamp> {
    // 12-28-2026 and 15:04:05.123+300, where the last part is minutes to add to reach UTC.
    let mut line = date.to_vec(); line.push(b' ');
    let cut = time.iter().rposition(|c| matches!(c, b'+' | b'-'));
    line.extend_from_slice(&time[..cut.unwrap_or(time.len())]);
    let mut st = stamp::read(&line)?;
    st.slashed = false;
    if let Some(c) = cut && let Ok(bias) = std::str::from_utf8(&time[c..]).unwrap_or("").parse::<i64>() && bias.abs() <= 900 { st.ms += bias * 60_000; st.zone = Zone::Stated; }
    Some(st)
}

fn json_get<'a>(v: &'a serde_json::Value, keys: &[&str]) -> Option<&'a serde_json::Value> { let o = v.as_object()?; keys.iter().find_map(|k| o.get(*k).or_else(|| o.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|x| x.1))) }
const TIME_KEYS: [&str; 9] = ["@timestamp", "timestamp", "time", "ts", "@t", "datetime", "date", "eventTime", "TimeGenerated"];
const LEVEL_KEYS: [&str; 7] = ["level", "severity", "lvl", "@l", "loglevel", "log.level", "levelname"];
const TEXT_KEYS: [&str; 6] = ["message", "msg", "@m", "@mt", "event", "text"];
const PART_KEYS: [&str; 7] = ["component", "logger", "service", "source", "module", "name", "program"];
fn json_time(v: &serde_json::Value) -> Option<Stamp> {
    match json_get(v, &TIME_KEYS)? {
        serde_json::Value::String(s) => stamp::read(s.as_bytes()).or_else(|| s.parse().ok().and_then(stamp::epoch).map(utc)),
        serde_json::Value::Number(n) => stamp::epoch(n.as_f64()?).map(utc),
        _ => None,
    }
}
fn utc(ms: i64) -> Stamp { Stamp { ms, zone: Zone::Stated, len: 0, yearless: false, slashed: false } }
fn json_level(v: &serde_json::Value) -> Level {
    match json_get(v, &LEVEL_KEYS) {
        Some(serde_json::Value::String(s)) => word_level(s.as_bytes()),
        // Bunyan and pino number their levels.
        Some(serde_json::Value::Number(n)) => match n.as_i64().unwrap_or(0) { 60.. => Level::Fatal, 50..60 => Level::Error, 40..50 => Level::Warn, 30..40 => Level::Info, 10..30 => Level::Debug, _ => Level::None },
        _ => Level::None,
    }
}

pub fn split_csv(s: &str, sep: u8) -> Vec<String> {
    let (mut out, mut cell, mut quoted) = (vec![], String::new(), false);
    let mut it = s.chars().peekable();
    while let Some(c) = it.next() {
        match c {
            '"' if quoted && it.peek() == Some(&'"') => { cell.push('"'); it.next(); }
            '"' => quoted = !quoted,
            c if c == sep as char && !quoted => out.push(std::mem::take(&mut cell)),
            c => cell.push(c),
        }
    }
    out.push(cell);
    out
}

/// Skips "<34>" and, for the newer syslog, the version after it.
fn after_priority(s: &[u8]) -> (Option<u32>, usize) {
    if s.first() != Some(&b'<') { return (None, 0); }
    let Some(end) = s.iter().take(5).position(|c| *c == b'>') else { return (None, 0) };
    let Some(n) = std::str::from_utf8(&s[1..end]).ok().and_then(|n| n.parse::<u32>().ok()).filter(|n| *n < 192) else { return (None, 0) };
    let mut i = end + 1;
    if s.get(i).is_some_and(u8::is_ascii_digit) && s.get(i + 1) == Some(&b' ') { i += 2; }
    (Some(n), i)
}
fn syslog_level(pri: u32) -> Level { match pri % 8 { 0..=2 => Level::Fatal, 3 => Level::Error, 4 => Level::Warn, 5 | 6 => Level::Info, _ => Level::Debug } }
fn status_level(code: &str) -> Level { match code.as_bytes().first() { Some(b'5') => Level::Error, Some(b'4') => Level::Warn, _ => Level::Info } }
fn access_time(s: &[u8]) -> Option<Stamp> { let at = s.iter().take(200).position(|c| *c == b'[')?; stamp::read(&s[at + 1..]) }
fn access_status(s: &[u8]) -> Option<&str> { let q = s.iter().rposition(|c| *c == b'"'); let mut after = None; let t = std::str::from_utf8(s).ok()?; for (i, _) in t.match_indices("\" ") { let w = t[i + 2..].split(' ').next()?; if w.len() == 3 && w.bytes().all(|c| c.is_ascii_digit()) { after = Some(w); break; } } q.and(after) }

impl Format {
    /// Looks at the first lines of a file and decides.
    pub fn detect(lines: &[&[u8]], file_name: &str) -> Format {
        let real: Vec<&[u8]> = lines.iter().map(|l| trim(l)).filter(|l| !l.is_empty()).take(400).collect();
        if real.is_empty() { return Format::Plain; }
        let share = |f: &dyn Fn(&[u8]) -> bool| real.iter().filter(|l| f(l)).count() as f32 / real.len() as f32;
        if share(&|l| l.starts_with(b"<![LOG[") || find(l, b"]LOG]!><time=").is_some()) > 0.2 || real.iter().take(40).any(|l| find(l, b"]LOG]!><time=").is_some()) { return Format::CmTrace; }
        if real[0] == b"[Device Install Log]" || real[0] == b"[Setup Online Device Install (Begin)]" || file_name.to_lowercase().starts_with("setupapi") { return Format::SetupApi; }
        if share(&|l| l.starts_with(b">>>  ") || l.starts_with(b"<<<  ")) > 0.02 && real.iter().any(|l| l.starts_with(b">>>  Section start ")) { return Format::SetupApi; }
        if share(&|l| l.first() == Some(&b'{') && serde_json::from_slice::<serde_json::Value>(l).is_ok()) > 0.7 { return Format::JsonLines; }
        if real.iter().take(8).any(|l| l.starts_with(b"#Fields:")) { return Format::W3c; }
        if share(&|l| access_time(l).is_some() && access_status(l).is_some()) > 0.7 { return Format::Access; }
        if share(&|l| after_priority(l).0.is_some() && stamp::read(&l[after_priority(l).1..]).is_some()) > 0.7 || share(&|l| stamp::read(l).is_some_and(|s| s.yearless)) > 0.6 { return Format::Syslog; }
        let head = String::from_utf8_lossy(real[0]).into_owned();
        for sep in [b',', b';', b'\t'] {
            let n = split_csv(&head, sep).len();
            let titled = split_csv(&head, sep).iter().all(|c| !c.trim().is_empty() && c.len() < 60 && !c.trim().as_bytes()[0].is_ascii_digit());
            let named = file_name.to_lowercase().ends_with(".csv") || file_name.to_lowercase().ends_with(".tsv");
            if n >= 2 && titled && real.len() > 1 && (named || n >= 4) && real[1..].iter().take(60).filter(|l| split_csv(&String::from_utf8_lossy(l), sep).len() == n).count() * 10 >= real[1..].len().min(60) * 8 {
                let time = (0..n).find(|&c| real[1..].iter().take(30).filter(|l| split_csv(&String::from_utf8_lossy(l), sep).get(c).is_some_and(|v| stamp::read(v.trim().as_bytes()).is_some())).count() * 10 >= real[1..].len().min(30) * 7);
                return Format::Csv { time, sep };
            }
        }
        // A time near the front, at whatever positions this file uses.
        let mut spots: Vec<(usize, usize)> = vec![];
        let mut timed = 0;
        for l in &real {
            for at in 0..l.len().min(48) {
                if (at == 0 || !l[at - 1].is_ascii_alphanumeric()) && stamp::read(&l[at..]).is_some() {
                    timed += 1;
                    match spots.iter_mut().find(|s| s.0 == at) { Some(s) => s.1 += 1, None => spots.push((at, 1)) }
                    break;
                }
            }
        }
        spots.retain(|s| s.1 * 20 >= timed);
        spots.sort_by_key(|s| std::cmp::Reverse(s.1));
        // Long stack traces and wrapped text mean most lines may carry no time.
        if timed >= 2 && timed * 25 >= real.len() || timed == 1 && real.len() <= 3 { return Format::Timed(spots.iter().map(|s| s.0).collect()); }
        Format::Plain
    }

    /// If this line begins a new entry, what it says about time and level.
    /// None means it belongs to the entry before it.
    pub fn head(&self, line: &[u8]) -> Option<Head> {
        let raw = line.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(line);
        let t = trim(raw);
        match self {
            Format::Plain => Some(Head { time: None, level: level_of(t) }),
            Format::Timed(spots) => { let at = spots.iter().find_map(|&at| stamp::read(raw.get(at..)?).map(|s| (at, s)))?; Some(Head { time: Some(at.1), level: level_of(&raw[at.0 + at.1.len..]) }) }
            Format::CmTrace => {
                if !t.starts_with(b"<![LOG[") && find(t, b"]LOG]!>").is_none() { return None; }
                if let Some(p) = find(t, b"]LOG]!>") {
                    // An entry that began on an earlier line ends here; its time is on this line.
                    if !t.starts_with(b"<![LOG[") { return None; }
                    return Some(cm_head(&t[p..], t));
                }
                Some(Head { time: None, level: level_of(&t[7..]) })
            }
            Format::SetupApi => {
                let time = t.strip_prefix(b">>>  Section start ").or(t.strip_prefix(b"<<<  Section end ")).and_then(stamp::read);
                let level = if t.starts_with(b"!!!") { Level::Error } else if t.starts_with(b"!") { Level::Warn } else if find(t, b"Exit status: FAILURE").is_some() { Level::Error } else { Level::Info };
                Some(Head { time, level })
            }
            Format::JsonLines => { let v = serde_json::from_slice::<serde_json::Value>(t).ok()?; Some(Head { time: json_time(&v), level: json_level(&v) }) }
            Format::Csv { time, sep } => {
                let s = String::from_utf8_lossy(t);
                let c = split_csv(&s, *sep);
                let time = time.and_then(|i| stamp::read(c.get(i)?.trim().as_bytes()));
                let level = c.iter().map(|v| word_level(v.trim().as_bytes())).find(|l| *l != Level::None).unwrap_or(Level::None);
                Some(Head { time, level })
            }
            Format::Access => { let time = access_time(t)?; Some(Head { time: Some(time), level: access_status(t).map_or(Level::Info, status_level) }) }
            Format::W3c => {
                if t.starts_with(b"#") { return Some(Head { time: None, level: Level::Debug }); }
                let mut time = stamp::read(t);
                // W3C logs are written in UTC by definition.
                if let Some(s) = &mut time { s.zone = Zone::Stated; }
                let text = std::str::from_utf8(t).unwrap_or("");
                let status = text.split(' ').filter(|w| w.len() == 3 && w.bytes().all(|c| c.is_ascii_digit())).find(|w| matches!(w.as_bytes()[0], b'1'..=b'5'));
                Some(Head { time, level: status.map_or(Level::Info, status_level) })
            }
            Format::Syslog => {
                let (pri, at) = after_priority(t);
                let time = stamp::read(&t[at..]);
                if pri.is_none() && time.is_none() { return None; }
                let rest = &t[at + time.map_or(0, |s| s.len)..];
                Some(Head { time, level: pri.map_or_else(|| level_of(rest), syslog_level) })
            }
        }
    }

    /// Splits a whole entry for display. The raw text is always kept elsewhere.
    pub fn parts(&self, text: &str, header: &[String]) -> Parts {
        let t = text.trim_start_matches('\u{feff}').trim_end();
        let own = |s: &str| s.trim().to_string();
        match self {
            Format::Plain | Format::SetupApi => Parts { message: t.to_string(), ..Default::default() },
            Format::CmTrace => {
                let body = t.strip_prefix("<![LOG[").unwrap_or(t);
                let Some(p) = body.rfind("]LOG]!>") else { return Parts { message: own(body), ..Default::default() } };
                let tail = body[p..].as_bytes();
                let get = |n: &str| attr(tail, n).map(|v| String::from_utf8_lossy(v).into_owned()).filter(|v| !v.is_empty());
                let extra = [("Thread", "thread"), ("Source file", "file"), ("Context", "context")].into_iter().filter_map(|(l, k)| Some((l.to_string(), get(k)?))).collect();
                Parts { component: get("component").unwrap_or_default(), message: own(&body[..p]), extra }
            }
            Format::JsonLines => {
                let Ok(v) = serde_json::from_str::<serde_json::Value>(t) else { return Parts { message: t.into(), ..Default::default() } };
                let show = |v: &serde_json::Value| v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string());
                let message = json_get(&v, &TEXT_KEYS).map(show).unwrap_or_else(|| t.to_string());
                let component = json_get(&v, &PART_KEYS).and_then(|v| v.as_str()).unwrap_or("").to_string();
                let known = |k: &str| [&TIME_KEYS[..], &LEVEL_KEYS[..], &TEXT_KEYS[..]].concat().iter().any(|n| n.eq_ignore_ascii_case(k));
                let extra = v.as_object().map(|o| o.iter().filter(|(k, _)| !known(k)).map(|(k, v)| (k.clone(), show(v))).collect()).unwrap_or_default();
                Parts { component, message, extra }
            }
            Format::Csv { time, sep } => {
                let c = split_csv(t, *sep);
                let extra: Vec<_> = c.iter().enumerate().filter(|(_, v)| !v.trim().is_empty()).map(|(i, v)| (header.get(i).cloned().unwrap_or_else(|| format!("Column {}", i + 1)), own(v))).collect();
                Parts { component: String::new(), message: c.iter().enumerate().filter(|(i, v)| Some(*i) != *time && !v.trim().is_empty()).map(|(_, v)| own(v)).collect::<Vec<_>>().join("   "), extra }
            }
            Format::W3c => {
                let c: Vec<&str> = t.split(' ').collect();
                let extra = if t.starts_with('#') { vec![] } else { c.iter().enumerate().filter(|(_, v)| **v != "-").map(|(i, v)| (header.get(i).cloned().unwrap_or_else(|| format!("Field {}", i + 1)), v.to_string())).collect() };
                Parts { component: String::new(), message: if t.starts_with('#') { t.into() } else { c.iter().skip(2).filter(|v| **v != "-").copied().collect::<Vec<_>>().join(" ") }, extra }
            }
            Format::Access => { let m = t.find('[').and_then(|a| t[a..].find(']').map(|b| (a, a + b + 1))); match m { Some((a, b)) => Parts { component: t[..a].split(' ').next().unwrap_or("").into(), message: own(&t[b..]), extra: vec![] }, None => Parts { message: t.into(), ..Default::default() } } }
            Format::Syslog => {
                let (_, at) = after_priority(t.as_bytes());
                let used = at + stamp::read(&t.as_bytes()[at..]).map_or(0, |s| s.len);
                let rest = t.get(used..).unwrap_or(t).trim_start();
                let (host, body) = rest.split_once(' ').unwrap_or(("", rest));
                match body.split_once(": ") { Some((tag, m)) if tag.len() < 50 && !tag.contains(' ') => Parts { component: tag.split('[').next().unwrap_or(tag).into(), message: own(m), extra: vec![("Host".into(), host.into()), ("Program".into(), tag.into())] }, _ => Parts { component: String::new(), message: own(body), extra: vec![("Host".into(), host.into())] } }
            }
            Format::Timed(spots) => {
                let b = t.as_bytes();
                let Some((at, s)) = spots.iter().find_map(|&at| stamp::read(b.get(at..)?).map(|s| (at, s))) else { return Parts { message: t.into(), ..Default::default() } };
                let skip = |s: &str| s.trim_start_matches([' ', ',', '\t', ']', '|', ':', '-', ')', ';']).to_string();
                let mut rest = skip(t.get(at + s.len..).unwrap_or(""));
                let mut component = String::new();
                // [component] right after the time, as Docker writes it.
                if let Some(r) = rest.strip_prefix('[') && let Some(e) = r.find(']') && e < 60 && r[..e].contains(':') && r.as_bytes()[0].is_ascii_digit() { rest = skip(&r[e + 1..]); }
                if let Some(r) = rest.strip_prefix('[') && let Some(e) = r.find(']') && e < 60 && stated_level(rest.as_bytes()[..e + 2].as_ref()).is_none() { component = r[..e].trim().to_string(); rest = skip(&r[e + 1..]); }
                if let Some((_, e)) = stated_level(rest.as_bytes()) && e < 24 && rest.is_char_boundary(e) && rest[..e].trim_start_matches(['[', '(', '<', '|']).bytes().all(|c| c.is_ascii_alphanumeric()) {
                    rest = skip(&rest[e..]);
                    // CBS and DISM name the component next, padded with spaces.
                    if component.is_empty() && let Some((c, m)) = rest.split_once("  ") && c.len() < 16 && !c.is_empty() && !c.contains(' ') { component = c.into(); rest = m.trim_start().into(); }
                }
                // Some programs wrap another log's line, time and all.
                if let Some(s) = stamp::read(rest.as_bytes()) { rest = skip(&rest[s.len..]); }
                if component.is_empty() && let Some(r) = rest.strip_prefix('[') && let Some(e) = r.find(']') && e < 60 { component = r[..e].trim().to_string(); rest = skip(&r[e + 1..]); }
                if rest.starts_with('{') && serde_json::from_str::<serde_json::Value>(rest.trim_end()).is_ok() {
                    let mut p = Format::JsonLines.parts(&rest, header);
                    if p.component.is_empty() { p.component = component; }
                    return p;
                }
                if at > 1 && component.is_empty() { component = t[..at].trim_matches(['[', ' ', '|', '-', '<', '(']).to_string(); }
                Parts { component, message: rest.trim_end().to_string(), extra: vec![] }
            }
        }
    }
}
fn cm_head(tail: &[u8], whole: &[u8]) -> Head {
    let time = attr(tail, "date").zip(attr(tail, "time")).and_then(|(d, t)| cm_time(d, t));
    let level = match attr(tail, "type") { Some(b"3") => Level::Error, Some(b"2") => Level::Warn, Some(b"0") | Some(b"4") | Some(b"5") => Level::Debug, _ => { let l = implied_level(whole); if l == Level::None { Level::Info } else { l } } };
    Head { time, level }
}
/// A CMTrace entry that spans lines carries its time and type on its last one.
pub fn cm_ending(line: &[u8]) -> Option<Head> { let t = trim(line); let p = find(t, b"]LOG]!>")?; Some(cm_head(&t[p..], &t[..p])) }

#[cfg(test)]
mod tests {
    use super::*;
    fn det(s: &str, n: &str) -> Format { Format::detect(&s.lines().map(str::as_bytes).collect::<Vec<_>>(), n) }
    fn hd(f: &Format, s: &str) -> Head { f.head(s.as_bytes()).unwrap_or_else(|| panic!("{s}")) }
    #[test] fn cmtrace() {
        let s = r#"<![LOG[Policy download failed, error 0x80070005]LOG]!><time="15:04:05.123+300" date="12-28-2026" component="PolicyAgent" context="" type="3" thread="4242" file="agent.cpp:12">"#;
        let f = det(s, "a.log");
        assert_eq!(f, Format::CmTrace);
        let h = hd(&f, s);
        assert_eq!((h.level, h.time.unwrap().ms, h.time.unwrap().zone), (Level::Error, stamp::read(b"2026-12-28T20:04:05.123Z").unwrap().ms, Zone::Stated));
        let p = f.parts(s, &[]);
        assert_eq!((p.component.as_str(), p.message.as_str(), p.extra[0].1.as_str()), ("PolicyAgent", "Policy download failed, error 0x80070005", "4242"));
    }
    #[test] fn servicing() {
        let s = "2026-12-28 06:05:59, Info                  CBS    Starting TrustedInstaller\n2026-12-28 06:06:00, Error                 CBS    Failed to open [HRESULT = 0x80070002]\n  continued";
        let f = det(s, "CBS.log");
        assert_eq!(f, Format::Timed(vec![0]));
        assert_eq!(hd(&f, s.lines().nth(1).unwrap()).level, Level::Error);
        assert!(f.head(b"  continued").is_none());
        let p = f.parts(s.lines().next().unwrap(), &[]);
        assert_eq!((p.component.as_str(), p.message.as_str()), ("CBS", "Starting TrustedInstaller"));
    }
    #[test] fn docker_and_bracketed() {
        let s = "[2026-12-22T15:31:20.123456789Z][com.docker.backend][I] starting up\n[2026-12-22T15:31:21.123456789Z][com.docker.backend][E] it broke";
        let f = det(s, "x.log");
        assert_eq!(hd(&f, s.lines().nth(1).unwrap()).level, Level::Error);
        let p = f.parts(s.lines().next().unwrap(), &[]);
        assert_eq!((p.component.as_str(), p.message.as_str()), ("com.docker.backend", "starting up"));
    }
    #[test] fn a_log_inside_a_log() {
        let s = "[2026-12-22T15:31:20.123456789Z][2026-12-22T15:31:20Z][main.idle   ] event\n[2026-12-22T15:31:20.123456789Z]{\"component\":\"api\",\"level\":\"info\",\"msg\":\"GET\"}";
        let f = det(s, "m.log");
        let p = |n: usize| f.parts(s.lines().nth(n).unwrap(), &[]);
        assert_eq!((p(0).component.as_str(), p(0).message.as_str()), ("main.idle", "event"));
        assert_eq!((p(1).component.as_str(), p(1).message.as_str()), ("api", "GET"));
        assert_eq!(det("[Device Install Log]\n     OS Version = 10.0", "x"), Format::SetupApi);
    }
    #[test] fn json() {
        let s = r#"{"ts":1798484645.5,"level":"warn","msg":"slow","logger":"db","ms":912}"#;
        let f = det(s, "x.jsonl");
        assert_eq!((f.clone(), hd(&f, s).level, hd(&f, s).time.unwrap().ms), (Format::JsonLines, Level::Warn, 1798484645500));
        let p = f.parts(s, &[]);
        assert_eq!((p.component.as_str(), p.message.as_str()), ("db", "slow"));
        assert!(p.extra.contains(&("ms".into(), "912".into())));
    }
    #[test] fn syslog_old_and_new() {
        let s = "<34>Dec 28 15:04:05 fw01 sshd[99]: Failed password\n<38>Dec 28 15:04:06 fw01 sshd[99]: Accepted";
        let f = det(s, "syslog");
        assert_eq!((f.clone(), hd(&f, s.lines().next().unwrap()).level), (Format::Syslog, Level::Fatal));
        assert_eq!(f.parts(s.lines().next().unwrap(), &[]).component, "sshd");
        let n = "<165>1 2026-12-28T15:04:05.003Z host app 12 ID47 - hello\n<165>1 2026-12-28T15:04:06.003Z host app 12 ID47 - hello";
        assert_eq!(hd(&det(n, "s"), n.lines().next().unwrap()).time.unwrap().zone, Zone::Stated);
    }
    #[test] fn web_and_tables() {
        let a = "1.2.3.4 - bob [28/Dec/2026:15:04:05 -0500] \"GET /x HTTP/1.1\" 500 12 \"-\" \"curl\"";
        assert_eq!((det(a, "access.log"), hd(&Format::Access, a).level), (Format::Access, Level::Error));
        let w = "#Software: IIS\n#Fields: date time s-ip cs-method cs-uri-stem sc-status\n2026-12-28 15:04:05 10.0.0.1 GET /x 404";
        assert_eq!((det(w, "u.log"), hd(&Format::W3c, w.lines().last().unwrap()).level, hd(&Format::W3c, w.lines().last().unwrap()).time.unwrap().zone), (Format::W3c, Level::Warn, Zone::Stated));
        let c = "User,When,Level,Note\nbob,2026-12-28 15:04:05,Error,\"a, b\"\namy,2026-12-28 15:04:06,Info,ok";
        assert_eq!(det(c, "x.csv"), Format::Csv { time: Some(1), sep: b',' });
        assert_eq!(hd(&det(c, "x.csv"), "bob,2026-12-28 15:04:05,Error,\"a, b\"").level, Level::Error);
    }
    #[test] fn driver_installs() {
        let s = ">>>  [Device Install]\n>>>  Section start 2026/12/09 02:14:24.123\n     dvi: ok\n!!!  dvi: broke\n<<<  Section end 2026/12/09 02:14:25.000\n<<<  [Exit status: SUCCESS]";
        let f = det(s, "setupapi.dev.log");
        assert_eq!((f.clone(), hd(&f, "!!!  dvi: broke").level, hd(&f, "!    dvi: hm").level), (Format::SetupApi, Level::Error, Level::Warn));
        assert!(hd(&f, s.lines().nth(1).unwrap()).time.is_some());
    }
    #[test] fn false_alarms() {
        for s in ["Completed with 0 errors", "error: 0", "errorCode=0 ok", "no error found", "Result 0x0, error 0x0", "Finished without errors, 0 failed"] { assert_eq!(implied_level(s.as_bytes()), Level::None, "{s}"); }
        for s in ["Failed to start", "5 errors", "error 0x80070005", "Unhandled exception"] { assert_eq!(implied_level(s.as_bytes()), Level::Error, "{s}"); }
        assert_eq!(level_of(b"INFO request failed"), Level::Info);
        assert_eq!(level_of(b"time=now level=error msg=x"), Level::Error);
    }
    #[test] fn plain_stays_plain() { assert_eq!(det("hello\nthere\nthis is text", "notes.txt"), Format::Plain); assert_eq!(det("", "x"), Format::Plain); }
}
