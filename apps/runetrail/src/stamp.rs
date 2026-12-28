//! Reading a time out of the text of a log line, without guessing in silence:
//! every result says how sure it is about the zone and the date.

/// What a log says about its own clock.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Zone { /// Stated in the line (Z, UTC or an offset); the time is already UTC.
    Stated, /// Not stated. The time is wall-clock time somewhere.
    #[default] Unstated }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Stamp { pub ms: i64, pub zone: Zone, /// Bytes used.
    pub len: usize, /// The line gives no year.
    pub yearless: bool, /// 03/04/2026 could be March or April; the first number read as the month.
    pub slashed: bool }

/// Days since 1970 for a civil date.
pub fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719468
}
/// (year, month, day) for days since 1970.
pub fn civil(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

struct Cur<'a> { s: &'a [u8], i: usize }
impl Cur<'_> {
    fn peek(&self) -> u8 { self.s.get(self.i).copied().unwrap_or(0) }
    fn eat(&mut self, set: &[u8]) -> bool { let ok = self.i < self.s.len() && set.contains(&self.s[self.i]); if ok { self.i += 1; } ok }
    fn num(&mut self, min: usize, max: usize) -> Option<i64> {
        let (mut n, mut k) = (0i64, 0);
        while k < max && self.peek().is_ascii_digit() { n = n * 10 + (self.peek() - b'0') as i64; self.i += 1; k += 1; }
        (k >= min).then_some(n)
    }
    fn month(&mut self) -> Option<i64> {
        let w = self.s.get(self.i..self.i + 3)?;
        let m = [b"jan", b"feb", b"mar", b"apr", b"may", b"jun", b"jul", b"aug", b"sep", b"oct", b"nov", b"dec"].iter().position(|m| w.eq_ignore_ascii_case(*m))?;
        self.i += 3;
        Some(m as i64 + 1)
    }
    /// HH:MM[:SS[.fraction]] in milliseconds.
    fn clock(&mut self) -> Option<i64> {
        let h = self.num(1, 2)?;
        if !self.eat(b":") { return None; }
        let m = self.num(2, 2)?;
        let (mut s, mut ms) = (0, 0);
        if self.eat(b":") {
            s = self.num(2, 2)?;
            if matches!(self.peek(), b'.' | b',' | b':') && self.s.get(self.i + 1).is_some_and(u8::is_ascii_digit) {
                self.i += 1;
                let from = self.i;
                while self.peek().is_ascii_digit() { self.i += 1; }
                for k in 0..3 { ms = ms * 10 + self.s[from..self.i].get(k).map_or(0, |c| (c - b'0') as i64); }
            }
        }
        (h < 24 && m < 60 && s < 61).then_some(((h * 60 + m) * 60 + s) * 1000 + ms)
    }
    /// AM/PM, applied to a clock time.
    fn half(&mut self, t: i64) -> i64 {
        let from = self.i;
        self.eat(b" ");
        let h = t / 3_600_000;
        match self.s.get(self.i..self.i + 2).map(|w| w.to_ascii_uppercase()).as_deref() {
            Some(b"AM") if h <= 12 => { self.i += 2; if h == 12 { t - 43_200_000 } else { t } }
            Some(b"PM") if h <= 12 => { self.i += 2; if h == 12 { t } else { t + 43_200_000 } }
            _ => { self.i = from; t }
        }
    }
    /// Minutes east of UTC, when the line says.
    fn zone(&mut self) -> Option<i64> {
        let from = self.i;
        self.eat(b" ");
        if self.eat(b"Zz") { if !self.peek().is_ascii_alphanumeric() { return Some(0); } }
        else if self.s.get(self.i..self.i + 3).is_some_and(|w| w == b"UTC" || w == b"GMT") { self.i += 3; return Some(0); }
        else if matches!(self.peek(), b'+' | b'-') {
            let sign = if self.peek() == b'-' { -1 } else { 1 };
            self.i += 1;
            if let Some(h) = self.num(2, 2) {
                let colon = self.eat(b":");
                match self.num(2, 2) {
                    Some(m) if h <= 14 && m < 60 && !self.peek().is_ascii_digit() => return Some(sign * (h * 60 + m)),
                    None if !colon && h <= 14 && !self.peek().is_ascii_alphanumeric() => return Some(sign * h * 60),
                    _ => {}
                }
            }
        }
        self.i = from;
        None
    }
}
fn valid(y: i64, m: i64, d: i64) -> bool { (1970..2100).contains(&y) && (1..=12).contains(&m) && d >= 1 && d <= match m { 2 => 28 + (y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)) as i64, 4 | 6 | 9 | 11 => 30, _ => 31 } }

/// A time starting exactly at the front of `s`.
pub fn read(s: &[u8]) -> Option<Stamp> {
    let c0 = *s.first()?;
    let mut c = Cur { s, i: 0 };
    let done = |c: &mut Cur, y, m, d, t: i64, yearless, slashed| {
        if !valid(y, m, d) { return None; }
        let wall = days(y, m, d) * 86_400_000 + t;
        let zone = c.zone();
        Some(Stamp { ms: wall - zone.unwrap_or(0) * 60_000, zone: if zone.is_some() { Zone::Stated } else { Zone::Unstated }, len: c.i, yearless, slashed })
    };
    if c0.is_ascii_digit() {
        let a = c.num(1, 4)?;
        if c.i == 4 {
            // 2026-12-28 15:04:05
            if !c.eat(b"-/.") { return None; }
            let m = c.num(1, 2)?;
            if !c.eat(b"-/.") { return None; }
            let d = c.num(1, 2)?;
            if !c.eat(b"T t_,") { return None; }
            c.eat(b" ");
            let t = c.clock()?;
            let t = c.half(t);
            return done(&mut c, a, m, d, t, false, false);
        }
        if c.i > 2 { return None; }
        if c.eat(b"/- ") {
            let sep = s[c.i - 1];
            if let Some(m) = c.month() {
                // 28/Dec/2026:15:04:05 -0500
                if !c.eat(b"/- ") { return None; }
                let y = c.num(4, 4)?;
                if !c.eat(b": ") { return None; }
                let t = c.clock()?;
                return done(&mut c, y, m, a, t, false, false);
            }
            if sep == b' ' { return None; }
            // 12/28/2026 3:04:05 PM
            let b = c.num(1, 2)?;
            if !c.eat(b"/-") { return None; }
            let y = c.num(4, 4)?;
            if !c.eat(b" ,T") { return None; }
            c.eat(b" ");
            let t = c.clock()?;
            let t = c.half(t);
            let (m, d) = if a > 12 { (b, a) } else { (a, b) };
            return done(&mut c, y, m, d, t, false, a <= 12 && b <= 12 && a != b);
        }
        return None;
    }
    // Dec 28 15:04:05
    let m = c.month()?;
    if !c.eat(b" ") { return None; }
    c.eat(b" ");
    let d = c.num(1, 2)?;
    if !c.eat(b" ") { return None; }
    if let Some(y) = { let i = c.i; let y = c.num(4, 4); if y.is_none() || c.peek() != b' ' { c.i = i; None } else { c.i += 1; y } } {
        let t = c.clock()?;
        return done(&mut c, y, m, d, t, false, false);
    }
    let t = c.clock()?;
    done(&mut c, 2000, m, d, t, true, false)
}

/// Seconds, milliseconds, microseconds or nanoseconds since 1970, told apart by size.
pub fn epoch(n: f64) -> Option<i64> {
    let ms = match n.abs() { x if x < 1e8 => return None, x if x < 1e11 => n * 1e3, x if x < 1e14 => n, x if x < 1e17 => n / 1e3, _ => n / 1e6 };
    (ms < 4.1e12).then_some(ms as i64)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64, s: i64, ms: i64) -> i64 { days(y, mo, d) * 86_400_000 + ((h * 60 + mi) * 60 + s) * 1000 + ms }
    #[test] fn calendar() { for z in [-1, 0, 59, 60, 11016, 20815, 24836] { let (y, m, d) = civil(z); assert_eq!(days(y, m, d), z); } assert_eq!(civil(20815), (2026, 12, 28)); }
    #[test] fn many_ways_to_write_a_time() {
        let want = at(2026, 12, 28, 15, 4, 5, 0);
        for (s, zone) in [("2026-12-28 15:04:05 x", Zone::Unstated), ("2026-12-28T15:04:05Z", Zone::Stated), ("2026/12/28 15:04:05", Zone::Unstated), ("2026-12-28, 15:04:05,000 INFO", Zone::Unstated), ("2026-12-28T10:04:05-05:00", Zone::Stated), ("2026-12-28 20:34:05.000 +0530", Zone::Stated),
            ("28/Dec/2026:10:04:05 -0500", Zone::Stated), ("12/28/2026 3:04:05 PM", Zone::Unstated), ("28-12-2026 15:04:05", Zone::Unstated), ("Dec 28 2026 15:04:05", Zone::Unstated), ("2026-12-28 15:04:05 UTC", Zone::Stated)] {
            let r = read(s.as_bytes()).unwrap_or_else(|| panic!("{s}"));
            assert_eq!((r.ms, r.zone), (want, zone), "{s}");
        }
        assert_eq!(read(b"2026-12-28T15:04:05.123456789Z").unwrap().ms, want + 123);
        assert_eq!(read(b"12/28/2026 12:04:05 AM").unwrap().ms, at(2026, 12, 28, 0, 4, 5, 0));
        assert!(read(b"Dec  8 15:04:05 host").unwrap().yearless);
        assert!(read(b"03/04/2026 10:00:00").unwrap().slashed && !read(b"13/04/2026 10:00:00").unwrap().slashed);
    }
    #[test] fn not_times() { for s in ["", "2026", "10.0.26100.1 x", "2026-13-01 10:00:00", "2026-02-30 10:00:00", "2026-12-28 25:00:00", "1.2.3.4 - -", "May be fine", "12/28/26", "99 bottles", "Mar"] { assert!(read(s.as_bytes()).is_none(), "{s}"); } }
    #[test] fn epochs() { for n in [1798484645.0, 1798484645000.0, 1798484645000000.0, 1798484645000000000.0] { assert_eq!(epoch(n), Some(1798484645000)); } assert_eq!(epoch(42.0), None); }
}
