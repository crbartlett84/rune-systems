//! Reads the sheets of an Excel workbook, or a CSV file, as rows of text. Formulas aren't worked out and macros never run:
//! only what was saved in the cells is read.
use quick_xml::{Reader, events::{BytesStart, Event}};
use std::{collections::BTreeMap, io::Read};

const FILE: u64 = 300 << 20; const PART: u64 = 700 << 20; const CELLS: usize = 12_000_000;
pub type Rows = Vec<Vec<String>>;

/// The parts of a ZIP file, by name: where each starts, how it's packed, and its sizes.
struct Zip<'a> { b: &'a [u8], parts: BTreeMap<String, (usize, u16, usize, usize)> }
fn n(b: &[u8], at: usize, len: usize) -> Option<usize> { let s = b.get(at..at.checked_add(len)?)?; Some(s.iter().rev().fold(0, |a, x| a << 8 | *x as usize)) }
impl<'a> Zip<'a> {
    fn open(b: &'a [u8]) -> Option<Self> {
        let end = (0..=b.len().checked_sub(22)?).rev().take(66_000).find(|i| b[*i..].starts_with(b"PK\x05\x06"))?; let (count, mut at) = (n(b, end + 10, 2)?, n(b, end + 16, 4)?); let mut parts = BTreeMap::new();
        for _ in 0..count.min(5000) { if !b.get(at..)?.starts_with(b"PK\x01\x02") { return None; } let (how, small, big, name, extra, note, from) = (n(b, at + 10, 2)? as u16, n(b, at + 20, 4)?, n(b, at + 24, 4)?, n(b, at + 28, 2)?, n(b, at + 30, 2)?, n(b, at + 32, 2)?, n(b, at + 42, 4)?); parts.insert(String::from_utf8_lossy(b.get(at + 46..at + 46 + name)?).replace('\\', "/").to_lowercase(), (from, how, small, big)); at += 46 + name + extra + note; }
        Some(Self { b, parts })
    }
    /// One part, unpacked as it's read. It never gives more than the limit, whatever the file claims.
    fn part(&self, name: &str) -> Option<Box<dyn std::io::BufRead + 'a>> { let (from, how, small, _) = *self.parts.get(&name.trim_start_matches('/').to_lowercase())?; if !self.b.get(from..)?.starts_with(b"PK\x03\x04") { return None; } let at = from + 30 + n(self.b, from + 26, 2)? + n(self.b, from + 28, 2)?; let d = self.b.get(at..at.checked_add(small)?)?; Some(match how { 0 => Box::new(d), 8 => Box::new(std::io::BufReader::with_capacity(1 << 16, flate2::read::DeflateDecoder::new(d).take(PART))), _ => return None }) }
}
fn attr(e: &BytesStart, k: &str) -> Option<String> { e.attributes().flatten().find(|a| a.key.as_ref() == k.as_bytes() || a.key.local_name().as_ref() == k.as_bytes() && k == "id").map(|a| words(&a.value)) }
/// Text with XML's escapes undone.
fn words(b: &[u8]) -> String { let s = String::from_utf8_lossy(b); match quick_xml::escape::unescape(&s) { Ok(t) => t.into_owned(), Err(_) => s.into_owned() } }
/// What &lt; and the like stand for.
fn named(n: &[u8]) -> String { let mut b = vec![b'&']; b.extend_from_slice(n); b.push(b';'); words(&b) }
/// The column in a cell's name, like the 27 in AB12.
fn column(r: &str) -> Option<usize> { let c = r.bytes().take_while(u8::is_ascii_alphabetic).fold(0usize, |a, b| a.saturating_mul(26).saturating_add((b.to_ascii_uppercase() - b'A') as usize + 1)); (c > 0 && c <= 16_384).then(|| c - 1) }

const BAD: &str = "It isn't a workbook that RuneCloud can read. Save it again as .xlsx, and try that.";
/// Every sheet whose name is wanted, in the workbook's order.
pub fn read(b: &[u8], want: impl Fn(&str) -> bool) -> Result<Vec<(String, Rows)>, String> {
    if b.len() as u64 > FILE { return Err("The file is over 300 MB, which is more than RuneCloud reads.".into()); }
    if b.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) { return Err("The file is either an old .xls workbook, or it's protected by a password or a sensitivity label. Save an unprotected copy as .xlsx.".into()); }
    let z = Zip::open(b).ok_or(BAD)?; let mut links = BTreeMap::new(); let mut buf = vec![];
    let mut r = Reader::from_reader(z.part("xl/_rels/workbook.xml.rels").ok_or(BAD)?); loop { buf.clear(); match r.read_event_into(&mut buf).map_err(|_| BAD)? { Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == b"Relationship" => { if let (Some(i), Some(t)) = (e.attributes().flatten().find(|a| a.key.as_ref() == b"Id").map(|a| words(&a.value)), attr(&e, "Target")) { links.insert(i, if t.starts_with('/') { t } else { format!("xl/{t}") }); } } Event::Eof => break, _ => {} } }
    let mut names = vec![]; let mut r = Reader::from_reader(z.part("xl/workbook.xml").ok_or(BAD)?); loop { buf.clear(); match r.read_event_into(&mut buf).map_err(|_| BAD)? { Event::Start(e) | Event::Empty(e) if e.local_name().as_ref() == b"sheet" => { if let (Some(n), Some(i)) = (attr(&e, "name"), attr(&e, "id")) { names.push((n, i)); } } Event::Eof => break, _ => {} } }
    let mut shared: Vec<String> = vec![]; let mut size = 0; if let Some(p) = z.part("xl/sharedStrings.xml") { let mut r = Reader::from_reader(p); let (mut t, mut on, mut skip) = (String::new(), false, 0); loop { buf.clear(); match r.read_event_into(&mut buf).map_err(|_| BAD)? { Event::Start(e) => match e.local_name().as_ref() { b"si" => t.clear(), b"t" => on = true, b"rPh" => skip += 1, _ => {} }, Event::Empty(e) if e.local_name().as_ref() == b"si" => shared.push(String::new()), Event::End(e) => match e.local_name().as_ref() { b"si" => { size += t.len(); if size as u64 > PART { return Err("There's more text in the file than RuneCloud reads.".into()); } shared.push(std::mem::take(&mut t)); } b"t" => on = false, b"rPh" => skip -= 1, _ => {} }, Event::Text(x) if on && skip == 0 => t += &words(&x), Event::GeneralRef(x) if on && skip == 0 => t += &named(&x), Event::CData(x) if on => t += &String::from_utf8_lossy(&x), Event::Eof => break, _ => {} } } }
    let mut o = vec![]; let mut cells = 0; for (name, i) in names.into_iter().filter(|x| want(&x.0)) {
        let Some(p) = links.get(&i).and_then(|l| z.part(l)) else { return Err(format!("The sheet {name} couldn't be read. The file may be damaged.")) }; let mut r = Reader::from_reader(p); let mut rows: Rows = vec![]; let mut row: Vec<String> = vec![]; let (mut at, mut kind, mut v, mut on) = (0usize, String::new(), String::new(), false);
        loop { buf.clear(); match r.read_event_into(&mut buf).map_err(|_| format!("The sheet {name} couldn't be read. The file may be damaged."))? {
            Event::Start(e) => match e.local_name().as_ref() { b"row" => row.clear(), b"c" => { at = attr(&e, "r").and_then(|r| column(&r)).unwrap_or(row.len()); kind = attr(&e, "t").unwrap_or_default(); v.clear(); } b"v" | b"t" => on = true, _ => {} },
            Event::Text(x) if on => v += &words(&x), Event::GeneralRef(x) if on => v += &named(&x),
            Event::End(e) => match e.local_name().as_ref() { b"v" | b"t" => on = false, b"c" => { cells += 1; if cells > CELLS { return Err("There are more cells in the file than RuneCloud reads.".into()); } let t = match kind.as_str() { "s" => v.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(), "b" => if v.trim() == "1" { "True" } else { "False" }.into(), "e" => String::new(), _ => std::mem::take(&mut v) }; if row.len() <= at { row.resize(at + 1, String::new()); } row[at] = t; } b"row" => rows.push(std::mem::take(&mut row)), b"sheetData" => break, _ => {} },
            Event::Eof => break, _ => {}
        } } o.push((name, rows));
    } Ok(o)
}
/// A CSV file, with commas, semicolons or tabs.
pub fn csv(b: &[u8]) -> Result<Rows, String> {
    if b.len() as u64 > FILE { return Err("The file is over 300 MB, which is more than RuneCloud reads.".into()); } let s = if b.starts_with(&[0xFF, 0xFE]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()) } else { String::from_utf8_lossy(b.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(b)).into_owned() }; if s.contains('\0') { return Err("It isn't a CSV file.".into()); }
    let first = s.lines().next().unwrap_or(""); let by = [',', ';', '\t'].into_iter().max_by_key(|c| first.matches(*c).count()).unwrap_or(','); let (mut o, mut row, mut cell, mut held) = (vec![], vec![], String::new(), false); let mut i = s.chars().peekable();
    while let Some(c) = i.next() { if held { if c == '"' { if i.peek() == Some(&'"') { cell.push('"'); i.next(); } else { held = false; } } else { cell.push(c); } } else if c == '"' && cell.is_empty() { held = true; } else if c == by { row.push(std::mem::take(&mut cell)); } else if c == '\n' { row.push(std::mem::take(&mut cell)); o.push(std::mem::take(&mut row)); } else if c != '\r' { cell.push(c); } } if !cell.is_empty() || !row.is_empty() { row.push(cell); o.push(row); } Ok(o)
}
/// A sheet whose columns are found by name, whatever their order. The first row has the names.
pub struct Table<'a> { at: BTreeMap<String, usize>, rows: &'a [Vec<String>] }
fn plain(s: &str) -> String { s.to_lowercase().replace("mib", "mb").chars().filter(|c| c.is_alphanumeric() || *c == '#').collect() }
impl<'a> Table<'a> {
    pub fn new(r: &'a Rows) -> Self { let mut at = BTreeMap::new(); for (i, h) in r.first().into_iter().flatten().enumerate() { at.entry(plain(h)).or_insert(i); } Self { at, rows: r.get(1..).unwrap_or(&[]) } }
    pub fn has(&self, k: &[&str]) -> bool { k.iter().any(|k| self.at.contains_key(&plain(k))) }
    pub fn rows(&self) -> impl Iterator<Item = &'a Vec<String>> { self.rows.iter().filter(|r| r.iter().any(|c| !c.trim().is_empty())) }
    /// The first of these columns that there is.
    pub fn get(&self, r: &'a [String], k: &[&str]) -> &'a str { k.iter().find_map(|k| r.get(*self.at.get(&plain(k))?)).map_or("", |s| s.trim()) }
    pub fn num(&self, r: &'a [String], k: &[&str]) -> Option<f64> { number(self.get(r, k)) }
    pub fn yes(&self, r: &'a [String], k: &[&str]) -> bool { ["true", "yes", "1"].contains(&self.get(r, k).to_lowercase().as_str()) }
}
/// "1,024" and "1 024" are both 1024. A comma with two digits after it is a decimal one.
pub fn number(s: &str) -> Option<f64> { let s: String = s.chars().filter(|c| !c.is_whitespace() && *c != '\u{a0}' && *c != '\'').collect(); let s = match (s.rfind(','), s.rfind('.')) { (Some(c), None) if s.matches(',').count() == 1 && s.len() - c != 4 => s.replace(',', "."), (Some(c), Some(d)) if c > d => s.replace('.', "").replace(',', "."), _ => s.replace(',', "") }; s.parse::<f64>().ok().filter(|n| n.is_finite()) }
