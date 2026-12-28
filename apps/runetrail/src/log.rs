//! One open log. The file is never loaded: an index of where each entry starts,
//! when it happened and how bad it is stays in memory, about 17 bytes an entry,
//! and text is read from disk only for the rows on screen.
use crate::{format::{Format, Head, Level, cm_ending}, stamp::{self, Zone}};
use std::{fs::File, path::{Path, PathBuf}, time::SystemTime};

const CHUNK: usize = 4 << 20;
/// A run of lines with no new entry is cut here, so one bad file can't become one endless entry.
const LONGEST: u64 = 256 << 10;
pub const NO_TIME: i64 = i64::MIN;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Text { Utf8, Utf16Le, Utf16Be }

/// How to read times that don't say which zone they are in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Clock { /// The clock of the PC RuneTrail runs on.
    #[default] ThisPc, Utc, /// Minutes east of UTC.
    Offset(i32) }

const LEVEL: u8 = 7;
const STATED: u8 = 8;
const OWN_TIME: u8 = 16;

pub struct Log {
    pub path: PathBuf,
    pub name: String,
    pub text: Text,
    pub format: Format,
    pub header: Vec<String>,
    pub clock: Clock,
    /// Some lines gave no year, or a day and month that could be either way round.
    pub yearless: bool,
    pub slashed: bool,
    /// Its times are finer than a second.
    pub fine: bool,
    /// Bytes in the file and bytes read into the index.
    pub size: u64,
    pub done: u64,
    file: File,
    born: Option<SystemTime>,
    year: i64,
    month: i64,
    start: Vec<u64>,
    time: Vec<i64>,
    flag: Vec<u8>,
    /// Where the last line begins if it had no line break yet, and how many entries came before it.
    open_line: Option<(u64, usize, i64)>,
    last_time: i64,
}

pub fn open_shared(p: &Path) -> std::io::Result<File> { File::open(p) }

pub enum Tail { Same, Grew, /// The file was replaced or cleared, and has been read again from the top.
    Restarted }

impl Log {
    pub fn open(path: &Path) -> std::io::Result<Log> {
        let file = open_shared(path)?;
        let meta = file.metadata()?;
        let mut head = vec![0u8; 256 << 10];
        let n = read_at(&file, 0, &mut head)?;
        head.truncate(n);
        let zeros = |odd: usize| head.iter().take(400).skip(odd).step_by(2).filter(|c| **c == 0).count() * 3 > head.len().min(400);
        let text = if head.starts_with(&[0xFF, 0xFE]) || zeros(1) { Text::Utf16Le } else if head.starts_with(&[0xFE, 0xFF]) || zeros(0) { Text::Utf16Be } else { Text::Utf8 };
        let sample = to_utf8(&head, text);
        let mut lines: Vec<&[u8]> = sample.split(|c| *c == b'\n').collect();
        if n == 256 << 10 { lines.pop(); }
        let name = path.file_name().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
        let format = Format::detect(&lines, &name);
        let header = match &format {
            Format::Csv { sep, .. } => crate::format::split_csv(String::from_utf8_lossy(lines[0]).trim_start_matches('\u{feff}').trim(), *sep).into_iter().map(|s| s.trim().to_string()).collect(),
            Format::W3c => lines.iter().find_map(|l| l.strip_prefix(b"#Fields:")).map(|l| String::from_utf8_lossy(l).split_whitespace().map(str::to_string).collect()).unwrap_or_default(),
            _ => vec![],
        };
        let touched = meta.modified().ok().and_then(|t| t.duration_since(SystemTime::UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs() as i64 / 86400);
        let (year, month, _) = stamp::civil(touched);
        Ok(Log { path: path.to_path_buf(), name, text, format, header, clock: Clock::ThisPc, yearless: false, slashed: false, fine: false, size: meta.len(), done: 0, file, born: meta.created().ok(), year, month, start: vec![], time: vec![], flag: vec![], open_line: None, last_time: NO_TIME })
    }

    pub fn len(&self) -> usize { self.start.len() }
    pub fn is_empty(&self) -> bool { self.start.is_empty() }
    pub fn level(&self, i: usize) -> Level { Level::from_u8(self.flag[i] & LEVEL) }
    /// Whether the entry gave its own time, rather than sharing the one before it.
    pub fn own_time(&self, i: usize) -> bool { self.flag[i] & OWN_TIME != 0 }
    /// Whether any time in the file has to be read by the clock setting.
    pub fn unstated(&self) -> bool { self.flag.iter().take(2000).any(|f| f & (STATED | OWN_TIME) == OWN_TIME) }
    pub fn timed(&self) -> bool { self.time.iter().take(2000).any(|t| *t != NO_TIME) || self.last_time != NO_TIME }

    /// When an entry happened, in UTC.
    pub fn utc(&self, i: usize) -> Option<i64> {
        let t = self.time[i];
        if t == NO_TIME { return None; }
        if self.flag[i] & STATED != 0 { return Some(t); }
        Some(match self.clock { Clock::Utc => t, Clock::Offset(m) => t - m as i64 * 60_000, Clock::ThisPc => t - local_offset(t) })
    }

    /// Reads the next stretch into the index. False once it has caught up.
    pub fn index_more(&mut self) -> std::io::Result<bool> {
        if self.done >= self.size { return Ok(false); }
        // A line that was still being written is read again from its start.
        if let Some((at, count, last)) = self.open_line.take() {
            self.start.truncate(count); self.time.truncate(count); self.flag.truncate(count);
            self.last_time = last;
            self.done = at;
        }
        let from = self.done;
        let mut buf = vec![0u8; CHUNK];
        let mut n;
        loop {
            let want = ((self.size - from) as usize).min(buf.len());
            n = read_at(&self.file, from, &mut buf[..want])?;
            let at_end = from + n as u64 >= self.size;
            if at_end || line_end(&buf[..n], self.text).is_some() { break; }
            // One line longer than the buffer.
            if buf.len() >= 64 << 20 { break; }
            let bigger = buf.len() * 2;
            buf.resize(bigger, 0);
        }
        if n == 0 { self.size = from; self.done = from; return Ok(false); }
        let at_end = from + n as u64 >= self.size;
        let cut = if at_end { n } else { line_end(&buf[..n], self.text).unwrap_or(n) };
        let unit = if self.text == Text::Utf8 { 1 } else { 2 };
        let mut at = 0;
        while at < cut {
            let end = next_line(&buf[at..cut], self.text).map(|e| at + e);
            let stop = end.unwrap_or(cut);
            if end.is_none() { self.open_line = Some((from + at as u64, self.start.len(), self.last_time)); }
            let raw = &buf[at..stop];
            if unit == 1 { self.line(from + at as u64, raw); } else { let s = to_utf8(raw, self.text); self.line(from + at as u64, &s); }
            at = stop;
        }
        self.done = from + cut as u64;
        Ok(self.done < self.size)
    }

    fn line(&mut self, at: u64, raw: &[u8]) {
        let blank = raw.iter().all(|c| c.is_ascii_whitespace());
        let head = if blank { None } else { self.format.head(raw) };
        let too_long = self.start.last().is_some_and(|s| at - s > LONGEST);
        match head {
            Some(h) => self.push(at, h),
            None if self.start.is_empty() || (too_long && !blank) => { if !blank { self.push(at, Head { time: None, level: Level::None }); } }
            None => {
                // The rest of a many-line CMTrace entry holds its time and type.
                if self.format == Format::CmTrace && let Some(h) = cm_ending(raw) && let Some(i) = self.start.len().checked_sub(1) && !self.own_time(i) {
                    self.start.pop().map(|s| { self.time.pop(); self.flag.pop(); self.push(s, h) });
                }
            }
        }
    }

    fn push(&mut self, at: u64, h: Head) {
        let mut flag = h.level as u8;
        if let Some(s) = h.time {
            let mut ms = s.ms;
            if s.yearless {
                self.yearless = true;
                // A month later than the file's own last change belongs to the year before.
                let (_, m, _) = stamp::civil(ms.div_euclid(86_400_000));
                let y = if m > self.month { self.year - 1 } else { self.year };
                ms += (stamp::days(y, 1, 1) - stamp::days(2000, 1, 1)) * 86_400_000;
                // 2000 was a leap year; most are not.
                if m > 2 && !(y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) { ms -= 86_400_000; }
            }
            self.slashed |= s.slashed;
            self.fine |= ms.rem_euclid(1000) != 0;
            flag |= OWN_TIME | if s.zone == Zone::Stated { STATED } else { 0 };
            self.last_time = ms;
        } else if self.last_time != NO_TIME && let Some(f) = self.flag.last() { flag |= f & STATED; }
        self.start.push(at);
        self.time.push(self.last_time);
        self.flag.push(flag);
    }

    /// Looks for new text, or for a file that was cleared or swapped for a new one.
    pub fn check(&mut self) -> std::io::Result<Tail> {
        let now = std::fs::metadata(&self.path)?;
        let replaced = now.len() < self.done || (now.created().ok() != self.born && now.created().is_ok());
        if replaced {
            let clock = self.clock;
            *self = Log::open(&self.path)?;
            self.clock = clock;
            return Ok(Tail::Restarted);
        }
        if now.len() == self.size && self.done >= self.size { return Ok(Tail::Same); }
        self.size = now.len();
        Ok(Tail::Grew)
    }

    /// Where an entry sits in the file.
    pub fn span(&self, i: usize) -> (u64, u64) { (self.start[i], self.start.get(i + 1).copied().unwrap_or(self.done)) }
    /// The text of one entry, up to `most` bytes.
    pub fn read(&self, i: usize, most: usize) -> String {
        let (a, b) = self.span(i);
        let bytes = self.bytes(a, ((b - a) as usize).min(most));
        String::from_utf8_lossy(&to_utf8(&bytes, self.text)).trim_start_matches('\u{feff}').trim_end().to_string()
    }
    pub fn bytes(&self, at: u64, n: usize) -> Vec<u8> {
        let mut buf = vec![0u8; n];
        let got = read_at(&self.file, at, &mut buf).unwrap_or(0);
        buf.truncate(got);
        buf
    }
    /// The entry that holds a position in the file.
    pub fn entry_at(&self, at: u64) -> usize { self.start.partition_point(|s| *s <= at).saturating_sub(1) }
    pub fn starts(&self) -> &[u64] { &self.start }
}

/// Fills as much of `buf` as the file has from `at`. Never touches a shared file
/// position, so the indexer, a search and the screen can all read at once.
fn read_at(f: &File, at: u64, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        #[cfg(windows)] let k = std::os::windows::fs::FileExt::seek_read(f, &mut buf[got..], at + got as u64);
        #[cfg(unix)] let k = std::os::unix::fs::FileExt::read_at(f, &mut buf[got..], at + got as u64);
        match k { Ok(0) => break, Ok(k) => got += k, Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {} Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break, Err(e) => return Err(e) }
    }
    Ok(got)
}
fn line_end(b: &[u8], t: Text) -> Option<usize> {
    match t { Text::Utf8 => memchr::memrchr(b'\n', b).map(|i| i + 1), _ => (0..b.len() / 2).rev().find(|&i| unit(b, i, t) == 10).map(|i| i * 2 + 2) }
}
fn next_line(b: &[u8], t: Text) -> Option<usize> {
    match t { Text::Utf8 => memchr::memchr(b'\n', b).map(|i| i + 1), _ => (0..b.len() / 2).find(|&i| unit(b, i, t) == 10).map(|i| i * 2 + 2) }
}
fn unit(b: &[u8], i: usize, t: Text) -> u16 { let p = [b[i * 2], b[i * 2 + 1]]; if t == Text::Utf16Le { u16::from_le_bytes(p) } else { u16::from_be_bytes(p) } }
pub fn to_utf8(b: &[u8], t: Text) -> std::borrow::Cow<'_, [u8]> {
    if t == Text::Utf8 { return b.into(); }
    let u: Vec<u16> = (0..b.len() / 2).map(|i| unit(b, i, t)).collect();
    String::from_utf16_lossy(&u).into_bytes().into()
}

/// How far this PC's clock was ahead of UTC at a wall-clock time, in milliseconds.
#[cfg(windows)]
pub fn local_offset(wall: i64) -> i64 {
    use std::cell::Cell;
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::*};
    // The answer only changes at a daylight-saving switch, so remember it by the hour.
    thread_local! { static LAST: Cell<(i64, i64)> = const { Cell::new((i64::MIN, 0)) }; }
    let hour = wall.div_euclid(3_600_000);
    let (h, o) = LAST.get();
    if h == hour { return o; }
    let ticks = |ms: i64| (ms + 11_644_473_600_000) * 10_000;
    let offset = unsafe {
        let t = ticks(hour * 3_600_000);
        let f = FILETIME { dwLowDateTime: t as u32, dwHighDateTime: (t >> 32) as u32 };
        let (mut l, mut u, mut g): (SYSTEMTIME, SYSTEMTIME, FILETIME) = std::mem::zeroed();
        if t < 0 || FileTimeToSystemTime(&f, &mut l) == 0 || TzSpecificLocalTimeToSystemTime(std::ptr::null(), &l, &mut u) == 0 || SystemTimeToFileTime(&u, &mut g) == 0 { 0 } else { (t - ((g.dwHighDateTime as i64) << 32 | g.dwLowDateTime as i64)) / 10_000 }
    };
    LAST.set((hour, offset));
    offset
}
#[cfg(not(windows))]
pub fn local_offset(_: i64) -> i64 { -5 * 3_600_000 }
/// A UTC time as this PC's wall-clock time.
pub fn to_local(utc: i64) -> i64 { let guess = utc + local_offset(utc); utc + local_offset(guess) }
