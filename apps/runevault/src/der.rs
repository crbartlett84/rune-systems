//! Just enough ASN.1 to read and write certificates. Reading never panics on bad input.
#[derive(Clone, Copy, Debug)]
pub struct Tlv<'a> { pub tag: u8, pub body: &'a [u8], pub all: &'a [u8] }

pub fn read(b: &[u8]) -> Option<(Tlv<'_>, &[u8])> {
    let (&tag, &first) = (b.first()?, b.get(1)?);
    if tag & 0x1f == 0x1f { return None; }
    let (len, head) = if first < 0x80 { (first as usize, 2) } else {
        let n = (first & 0x7f) as usize;
        if n == 0 || n > 4 { return None; }
        (b.get(2..2 + n)?.iter().fold(0usize, |a, x| a << 8 | *x as usize), 2 + n)
    };
    let end = head.checked_add(len)?;
    Some((Tlv { tag, body: b.get(head..end)?, all: &b[..end] }, &b[end..]))
}
impl<'a> Tlv<'a> {
    pub fn kids(&self) -> Kids<'a> { Kids(self.body) }
    pub fn is(&self, tag: u8) -> Option<Tlv<'a>> { (self.tag == tag).then_some(*self) }
    /// The bytes of a bit string, whole bytes only.
    pub fn bits(&self) -> Option<&'a [u8]> { if self.tag != 3 { return None; } let (pad, b) = self.body.split_first()?; (*pad < 8).then_some(b) }
    pub fn oid(&self) -> Option<String> { if self.tag == 6 { oid_text(self.body) } else { None } }
    /// A small whole number.
    pub fn small(&self) -> Option<u64> { (self.tag == 2 && !self.body.is_empty() && self.body.len() < 9 && self.body[0] < 0x80).then(|| self.body.iter().fold(0, |a, x| a << 8 | *x as u64)) }
    pub fn text(&self) -> String {
        match self.tag {
            0x1e => char::decode_utf16(self.body.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('\u{fffd}')).collect(),
            0x14 => self.body.iter().map(|b| *b as char).collect(),
            _ => String::from_utf8_lossy(self.body).into_owned(),
        }
    }
    /// Milliseconds since 1970.
    pub fn time(&self) -> Option<i64> {
        let s = std::str::from_utf8(self.body).ok()?;
        let n = |r: std::ops::Range<usize>| s.get(r).filter(|x| x.bytes().all(|b| b.is_ascii_digit()))?.parse::<i64>().ok();
        let (y, at) = match self.tag { 0x17 => { let y = n(0..2)?; (if y < 50 { 2000 + y } else { 1900 + y }, 2) } 0x18 => (n(0..4)?, 4), _ => return None };
        let (mo, d, h, mi) = (n(at..at + 2)?, n(at + 2..at + 4)?, n(at + 4..at + 6)?, n(at + 6..at + 8)?);
        if !(1..=12).contains(&mo) || !(1..=31).contains(&d) || h > 23 || mi > 59 { return None; }
        Some(((days(y, mo, d) * 24 + h) * 60 + mi) * 60_000 + n(at + 8..at + 10).unwrap_or(0) * 1000)
    }
}
pub struct Kids<'a>(&'a [u8]);
impl<'a> Iterator for Kids<'a> { type Item = Tlv<'a>; fn next(&mut self) -> Option<Tlv<'a>> { let (t, rest) = read(self.0)?; self.0 = rest; Some(t) } }
/// The one value `b` holds, if it is of this kind.
pub fn only(b: &[u8], tag: u8) -> Option<Tlv<'_>> { read(b)?.0.is(tag) }

pub fn days(y: i64, m: i64, d: i64) -> i64 { let y = if m <= 2 { y - 1 } else { y }; let era = y.div_euclid(400); let yoe = y - era * 400; let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1; era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468 }
/// Year, month, day, hour, minute, second.
pub fn civil(ms: i64) -> (i64, i64, i64, i64, i64, i64) {
    let (s, z) = (ms.div_euclid(1000), ms.div_euclid(86_400_000) + 719_468);
    let era = z.div_euclid(146_097); let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365; let doy = doe - (365 * yoe + yoe / 4 - yoe / 100); let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let t = s.rem_euclid(86_400);
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1, t / 3600, t / 60 % 60, t % 60)
}
pub fn oid_text(b: &[u8]) -> Option<String> {
    let mut out = String::new(); let mut n = 0u64; let mut first = true;
    for (i, x) in b.iter().enumerate() {
        n = n.checked_mul(128)?.checked_add((x & 0x7f) as u64)?;
        if x & 0x80 != 0 { if i + 1 == b.len() { return None; } continue; }
        if first { let a = (n / 40).min(2); out = format!("{a}.{}", n - a * 40); first = false; } else { out.push_str(&format!(".{n}")); }
        n = 0;
    }
    (!first).then_some(out)
}

pub fn tlv(tag: u8, body: &[u8]) -> Vec<u8> {
    let n = body.len(); let mut v = vec![tag];
    if n < 128 { v.push(n as u8) } else { let b = n.to_be_bytes(); let b = &b[b.iter().position(|x| *x != 0).unwrap()..]; v.push(0x80 | b.len() as u8); v.extend(b); }
    v.extend(body); v
}
pub fn seq(parts: &[&[u8]]) -> Vec<u8> { tlv(0x30, &parts.concat()) }
pub fn set(parts: &[&[u8]]) -> Vec<u8> { tlv(0x31, &parts.concat()) }
/// A whole number that is never negative.
pub fn int(b: &[u8]) -> Vec<u8> { let b = &b[b.iter().position(|x| *x != 0).unwrap_or(b.len().saturating_sub(1))..]; if b.first().is_none_or(|x| *x > 127) { tlv(2, &[&[0], b].concat()) } else { tlv(2, b) } }
pub fn octets(b: &[u8]) -> Vec<u8> { tlv(4, b) }
pub fn bits(b: &[u8]) -> Vec<u8> { tlv(3, &[&[0], b].concat()) }
pub fn oid(s: &str) -> Vec<u8> {
    let n: Vec<u64> = s.split('.').map(|x| x.parse().unwrap()).collect();
    let mut b = vec![];
    for v in std::iter::once(n[0] * 40 + n[1]).chain(n[2..].iter().copied()) { let mut t = vec![(v & 127) as u8]; let mut v = v >> 7; while v > 0 { t.push((v & 127) as u8 | 128); v >>= 7; } t.reverse(); b.extend(t); }
    tlv(6, &b)
}
pub fn null() -> Vec<u8> { vec![5, 0] }
pub fn time(ms: i64) -> Vec<u8> {
    let (y, m, d, h, i, s) = civil(ms);
    if (1950..2050).contains(&y) { tlv(0x17, format!("{:02}{m:02}{d:02}{h:02}{i:02}{s:02}Z", y % 100).as_bytes()) } else { tlv(0x18, format!("{y:04}{m:02}{d:02}{h:02}{i:02}{s:02}Z").as_bytes()) }
}
pub fn hex(b: &[u8], sep: &str) -> String { b.iter().map(|x| format!("{x:02X}")).collect::<Vec<_>>().join(sep) }
