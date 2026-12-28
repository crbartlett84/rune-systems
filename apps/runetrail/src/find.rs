//! Searching, merging and counting over open logs.
use crate::{format::Level, log::{Log, Text, to_utf8}};
use regex::bytes::{Regex, RegexBuilder};

/// Which entry of which log.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct At { pub log: u16, pub entry: u32 }

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Query { pub text: String, pub regex: bool, pub case: bool, pub worst: Option<Level> }
impl Query {
    pub fn is_all(&self) -> bool { self.text.is_empty() && self.worst.is_none() }
    pub fn pattern(&self) -> Result<Option<Regex>, String> {
        if self.text.is_empty() { return Ok(None); }
        let p = if self.regex { self.text.clone() } else { regex::escape(&self.text) };
        RegexBuilder::new(&p).case_insensitive(!self.case).multi_line(true).size_limit(20 << 20).build().map(Some).map_err(|e| match e { regex::Error::Syntax(s) => s.lines().last().unwrap_or("").trim_start_matches("error: ").to_string(), _ => "That pattern is too large".into() })
    }
}

/// The entries of one log that match, from entry `from` on. `keep_going` is asked
/// between stretches, so a search that is no longer wanted stops early.
pub fn search(log: &Log, q: &Query, re: Option<&Regex>, from: usize, mut keep_going: impl FnMut(&mut Vec<u32>) -> bool) -> Vec<u32> {
    let mut out = vec![];
    let loud = |i: usize| q.worst.is_none_or(|w| log.level(i) >= w);
    let Some(re) = re else {
        for i in from..log.len() { if loud(i) { out.push(i as u32); } if i & 0xFFFFF == 0 && !keep_going(&mut out) { break; } }
        return out;
    };
    let mut i = from;
    while i < log.len() {
        // A stretch of whole entries, about 8 MB of file.
        let a = log.span(i).0;
        let last = (log.entry_at(a + (8 << 20))).max(i);
        let end = log.span(last).1;
        let raw = log.bytes(a, (end - a) as usize);
        if log.text == Text::Utf8 {
            // One pass over the stretch, then place each hit in its entry.
            let mut at = 0;
            let mut e = i;
            while let Some(m) = re.find_at(&raw, at) {
                let pos = a + m.start() as u64;
                while e < last && log.span(e).1 <= pos { e += 1; }
                let next = (log.span(e).1 - a) as usize;
                if m.end() > next && m.start() < next { /* a match can't run from one entry into the next */ at = m.start() + 1; if re.find(&raw[m.start()..next.min(raw.len())]).is_none() { if at > raw.len() { break; } continue; } }
                if loud(e) { out.push(e as u32); }
                at = next.max(m.start() + 1);
                e += 1;
                if at >= raw.len() || e > last { break; }
            }
        } else {
            for e in i..=last { let (s, t) = log.span(e); let k = &raw[(s - a) as usize..((t - a) as usize).min(raw.len())]; if loud(e) && re.is_match(&to_utf8(k, log.text)) { out.push(e as u32); } }
        }
        i = last + 1;
        if !keep_going(&mut out) { break; }
    }
    out
}

/// Every chosen entry of every log, in the order things happened. Entries that
/// share a time keep their order in the file; entries with no time are left out.
pub fn merge(logs: &[(u16, &Log, Option<&[u32]>)]) -> Vec<At> {
    let mut all: Vec<(i64, At)> = vec![];
    for (id, log, rows) in logs {
        let mut add = |i: usize| if let Some(t) = log.utc(i) { all.push((t, At { log: *id, entry: i as u32 })); };
        match rows { Some(r) => r.iter().for_each(|i| add(*i as usize)), None => (0..log.len()).for_each(&mut add) }
    }
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// How much happened, and how much of it was bad, across a span of time.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Shape { pub from: i64, pub to: i64, pub all: Vec<u32>, pub bad: Vec<u32> }
pub fn shape(logs: &[&Log], slots: usize) -> Shape {
    let (mut lo, mut hi) = (i64::MAX, i64::MIN);
    for l in logs { for i in 0..l.len() { if let Some(t) = l.utc(i) { lo = lo.min(t); hi = hi.max(t); } } }
    if lo > hi { return Shape::default(); }
    let mut s = Shape { from: lo, to: hi.max(lo + 1), all: vec![0; slots], bad: vec![0; slots] };
    let wide = (s.to - s.from) as f64 / slots as f64;
    for l in logs { for i in 0..l.len() { if let Some(t) = l.utc(i) { let k = (((t - lo) as f64 / wide) as usize).min(slots - 1); s.all[k] += 1; if l.level(i) >= Level::Error { s.bad[k] += 1; } } } }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{format::Format, log::{Clock, Tail}, stamp};
    use std::{io::Write, path::PathBuf};
    fn file(name: &str, s: &[u8]) -> PathBuf { let d = std::env::temp_dir().join(format!("runetrail-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let p = d.join(name); std::fs::write(&p, s).unwrap(); p }
    fn load(p: &PathBuf) -> Log { let mut l = Log::open(p).unwrap(); while l.index_more().unwrap() {} l }
    fn hits(l: &Log, t: &str, regex: bool) -> Vec<u32> { let q = Query { text: t.into(), regex, ..Default::default() }; search(l, &q, q.pattern().unwrap().as_ref(), 0, |_| true) }

    #[test] fn entries_and_continuations() {
        let l = load(&file("a.log", b"2026-12-28 10:00:00 INFO one\r\n  more\r\n\r\n2026-12-28 10:00:01 ERROR two\r\n  at x\r\n"));
        assert_eq!((l.len(), l.read(0, 9999), l.level(1)), (2, "2026-12-28 10:00:00 INFO one\r\n  more".into(), Level::Error));
        assert_eq!((hits(&l, "MORE", false), hits(&l, "at x", false), hits(&l, "one|two", true), hits(&l, "zzz", false)), (vec![0], vec![1], vec![0, 1], vec![]));
        // `.` and `$` stay on their line, and nothing matches across two entries.
        assert_eq!(hits(&l, r"more\s+2026", true), Vec::<u32>::new());
    }
    #[test] fn tailing_a_half_written_line() {
        let p = file("t.log", b"2026-12-28 10:00:00 INFO one\n2026-12-28 10:00:01 INF");
        let mut l = load(&p);
        assert_eq!(l.len(), 2);
        let mut f = std::fs::OpenOptions::new().append(true).open(&p).unwrap();
        f.write_all(b"O two\n2026-12-28 10:00:02 ERROR three\n").unwrap();
        assert!(matches!(l.check().unwrap(), Tail::Grew));
        while l.index_more().unwrap() {}
        assert_eq!((l.len(), l.read(1, 99), l.level(2)), (3, "2026-12-28 10:00:01 INFO two".into(), Level::Error));
        assert!(matches!(l.check().unwrap(), Tail::Same));
        std::fs::write(&p, b"2026-12-28 11:00:00 INFO new\n").unwrap();
        assert!(matches!(l.check().unwrap(), Tail::Restarted));
        while l.index_more().unwrap() {}
        assert_eq!((l.len(), l.read(0, 99)), (1, "2026-12-28 11:00:00 INFO new".into()));
    }
    #[test] fn wide_text() {
        let s = "2026-12-28 10:00:00 INFO héllo\r\n2026-12-28 10:00:01 WARN two\r\n";
        let mut b = vec![0xFF, 0xFE]; for u in s.encode_utf16() { b.extend(u.to_le_bytes()); }
        let l = load(&file("w.log", &b));
        assert_eq!((l.text, l.len(), l.read(0, 999), l.level(1)), (Text::Utf16Le, 2, "2026-12-28 10:00:00 INFO héllo".into(), Level::Warn));
        assert_eq!(hits(&l, "HÉLLO", false), vec![0]);
    }
    #[test] fn one_timeline_across_zones() {
        // The first is this PC's clock (UTC-5 in tests); the second says UTC.
        let a = load(&file("m1.log", b"2026-12-28 10:00:00 a1\n2026-12-28 10:00:02 a2\n"));
        let b = load(&file("m2.log", b"2026-12-28T15:00:01Z b1\n2026-12-28T15:00:02Z b2\n"));
        #[cfg(not(windows))] {
            assert_eq!(merge(&[(0, &a, None), (1, &b, None)]).iter().map(|x| (x.log, x.entry)).collect::<Vec<_>>(), [(0, 0), (1, 0), (0, 1), (1, 1)]);
            assert_eq!(merge(&[(0, &a, Some(&[1])), (1, &b, None)]).len(), 3);
        }
        let mut a = a; a.clock = Clock::Utc;
        assert_eq!(merge(&[(0, &a, None), (1, &b, None)]).iter().map(|x| x.log).collect::<Vec<_>>(), [0, 0, 1, 1]);
        let s = shape(&[&a, &b], 10);
        assert_eq!((s.all.iter().sum::<u32>(), s.all[0], s.all[9]), (4, 2, 2));
    }
    #[test] fn a_year_is_worked_out() {
        let p = file("sys", b"Jan  2 10:00:00 h a: x\nMar  1 10:00:00 h a: x\nJan  3 10:00:00 h a: x\n");
        let l = load(&p);
        assert!(l.yearless);
        let (y, m, d) = stamp::civil(l.utc(1).unwrap().div_euclid(86_400_000));
        let now = stamp::civil(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64 / 86400);
        assert_eq!((y, m, d), (if now.1 >= 3 { now.0 } else { now.0 - 1 }, 3, 1));
    }
    #[test] fn many_line_cmtrace() {
        let l = load(&file("c.log", b"<![LOG[first\r\nsecond]LOG]!><time=\"15:04:05.123+300\" date=\"12-28-2026\" component=\"X\" context=\"\" type=\"3\" thread=\"1\" file=\"\">\r\n<![LOG[next]LOG]!><time=\"15:04:06.123+300\" date=\"12-28-2026\" component=\"X\" context=\"\" type=\"1\" thread=\"1\" file=\"\">\r\n"));
        assert_eq!((l.format.clone(), l.len(), l.level(0), l.own_time(0)), (Format::CmTrace, 2, Level::Error, true));
        assert_eq!(l.utc(1).unwrap() - l.utc(0).unwrap(), 1000);
        assert_eq!(l.format.parts(&l.read(0, 999), &[]).message, "first\r\nsecond");
    }
    #[test] fn odd_files() {
        for (n, b) in [("e.log", &b""[..]), ("nl.log", b"\n\n\n"), ("bin.log", &[0u8, 1, 2, 255, 254, 10, 0, 7][..]), ("one.log", b"x")] { let l = load(&file(n, b)); let _ = hits(&l, "x", false); for i in 0..l.len() { let _ = l.format.parts(&l.read(i, 99), &[]); } }
        let long = vec![b'a'; 9 << 20];
        let l = load(&file("long.log", &long));
        assert_eq!((l.len(), l.read(0, 100).len(), hits(&l, "aaa", false)), (1, 100, vec![0]));
    }
    #[test] fn bad_patterns_explain_themselves() { let q = Query { text: "a(".into(), regex: true, ..Default::default() }; assert!(q.pattern().unwrap_err().contains("unclosed")); }
    #[test] fn levels_filter() { let l = load(&file("lv.log", b"2026-12-28 10:00:00 INFO a\n2026-12-28 10:00:01 ERROR a\n2026-12-28 10:00:01 WARN a\n")); let q = Query { text: "a".into(), worst: Some(Level::Warn), ..Default::default() }; assert_eq!(search(&l, &q, q.pattern().unwrap().as_ref(), 0, |_| true), vec![1, 2]); }
}
