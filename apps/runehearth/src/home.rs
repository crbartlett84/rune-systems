//! Looking across every board: what's due, searching, the calendar feed, and nightly copies.
use crate::store::*;
use jiff::{ToSpan, civil::Date};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{fs, path::Path};

/// Everything with a due date that isn't finished, soonest first, plus what got done lately.
pub fn due(c: &Connection, me: &Person) -> R<Value> {
    let t = today(); let far = t.checked_add(35.days()).map_err(|e| e.to_string())?; let mut out: Vec<Value> = vec![]; let mut undated = 0; let bs: Vec<Board> = boards(c, me)?.into_iter().filter(|b| !b.archived).collect();
    for b in &bs { for i in items(c, b.id)? { if i.done { continue; } match day(i.vals.get("due")) { Some(d) if d <= far => out.push(json!({ "due": i.vals["due"], "days": (d - t).get_days(), "item": i, "board": b.name, "color": b.color })), Some(_) => {} None => undated += 1 } } }
    out.sort_by(|a, b| a["due"].as_str().cmp(&b["due"].as_str())); let see: Vec<i64> = bs.iter().map(|b| b.id).collect();
    let done: Vec<(i64, String, Option<i64>, i64)> = c.prepare_cached("SELECT d.at,i.name,d.person,i.board FROM dones d JOIN items i ON i.id=d.item WHERE d.at>? AND i.trashed IS NULL ORDER BY d.at DESC LIMIT 200").and_then(|mut s| s.query_map([now() - 7 * 86400], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?.collect()).map_err(oops)?;
    Ok(json!({ "today": t.to_string(), "events": crate::calendars::between(c, me, &t.to_string(), &t.checked_add(6.days()).unwrap_or(t).to_string())?, "due": out, "undated": undated, "done": done.into_iter().filter(|d| see.contains(&d.3)).map(|d| json!({ "at": d.0, "name": d.1, "person": d.2 })).collect::<Vec<_>>() }))
}
/// Everything on the calendar between two days: what's due on boards, and what's on in calendars from elsewhere.
pub fn agenda(c: &Connection, me: &Person, from: &str, to: &str) -> R<Value> { let p = |s: &str| s.parse::<Date>().map_err(|_| "Say from which day to which, such as 2027-01-04.".to_string()); let (a, z) = (p(from)?, p(to)?); if (z - a).get_days() > 400 { return Err("Ask for less than a year at a time.".into()); } let mut v = vec![]; for b in boards(c, me)?.into_iter().filter(|b| !b.archived) { for i in items(c, b.id)? { if day(i.vals.get("due")).is_some_and(|d| d >= a && d <= z) { v.push(json!({ "item": i, "board": b.name, "color": b.color })); } } } Ok(json!({ "items": v, "events": crate::calendars::between(c, me, &a.to_string(), &z.to_string())? })) }
pub fn search(c: &Connection, q: &str, me: &Person) -> R<Vec<Value>> { let q = q.trim().to_lowercase(); if q.is_empty() { return Ok(vec![]); } let words: Vec<&str> = q.split_whitespace().collect(); let mut out = vec![]; for b in boards(c, me)? { for i in items(c, b.id)? { let mut t = i.name.to_lowercase(); for v in i.vals.values() { if let Some(s) = v.as_str() { t.push(' '); t += &s.to_lowercase(); } } for s in &i.steps { t.push(' '); t += &s.text.to_lowercase(); } if words.iter().all(|w| t.contains(w)) { out.push(json!({ "item": i, "board": b.name, "color": b.color })); if out.len() >= 60 { return Ok(out); } } } } Ok(out) }

fn ics(s: &str) -> String { s.replace('\\', "\\\\").replace(';', "\\;").replace(',', "\\,").replace('\n', "\\n").replace('\r', "") }
/// Lines may be at most 75 bytes, and a letter mustn't be cut in half.
fn fold(l: &str) -> String { let mut o = String::new(); let mut n = 0; for c in l.chars() { if n + c.len_utf8() > 73 { o += "\r\n "; n = 1; } o.push(c); n += c.len_utf8(); } o + "\r\n" }
pub fn calendar(c: &Connection, me: &Person, only_mine: bool) -> R<String> {
    let all = people(c)?; let mut o = String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//RuneSystems//RuneHearth//EN\r\nCALSCALE:GREGORIAN\r\nX-WR-CALNAME:RuneHearth\r\nREFRESH-INTERVAL;VALUE=DURATION:PT1H\r\n"); let stamp = jiff::Timestamp::now().strftime("%Y%m%dT%H%M%SZ").to_string();
    for b in boards(c, me)?.into_iter().filter(|b| !b.archived) { for i in items(c, b.id)? { let Some(d) = day(i.vals.get("due")) else { continue }; if i.done { continue; } let who: Vec<i64> = i.vals.get("who").and_then(|w| w.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default(); if only_mine && !who.is_empty() && !who.contains(&me.id) { continue; }
        let names: Vec<_> = all.iter().filter(|p| who.contains(&p.id)).map(|p| p.name.as_str()).collect(); let raw = i.vals["due"].as_str().unwrap_or(""); o += "BEGIN:VEVENT\r\n"; o += &format!("UID:runehearth-{}@runehearth\r\nDTSTAMP:{stamp}\r\nSEQUENCE:{}\r\n", i.id, i.rev); match raw.get(11..16) { Some(t) => o += &format!("DTSTART:{}T{}00\r\nDURATION:PT30M\r\n", d.strftime("%Y%m%d"), t.replace(':', "")), None => o += &format!("DTSTART;VALUE=DATE:{}\r\nDTEND;VALUE=DATE:{}\r\nTRANSP:TRANSPARENT\r\n", d.strftime("%Y%m%d"), d.tomorrow().unwrap_or(d).strftime("%Y%m%d")) } o += &fold(&format!("SUMMARY:{}", ics(&if names.is_empty() { i.name.clone() } else { format!("{} ({})", i.name, names.join(", ")) }))); o += &fold(&format!("DESCRIPTION:{}", ics(&format!("On {}", b.name)))); o += "END:VEVENT\r\n"; } } Ok(o + "END:VCALENDAR\r\n")
}
/// One copy a day, two weeks kept. The copy is whole even while people are using it.
pub fn back_up(c: &Connection, home: &Path, d: Date) { let dir = home.join("copies"); let f = dir.join(format!("{d}.db")); if f.exists() || fs::create_dir_all(&dir).is_err() { return; } let t = dir.join("part"); fs::remove_file(&t).ok(); if let Err(e) = c.execute("VACUUM INTO ?", [t.to_string_lossy()]) { eprintln!("Couldn't make today's copy: {e}"); return; } fs::rename(t, f).ok(); let mut v: Vec<_> = fs::read_dir(&dir).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e == "db")).collect(); v.sort(); while v.len() > 14 { fs::remove_file(v.remove(0)).ok(); } }
#[cfg(test)] mod tests { use super::*; #[test] fn folding_keeps_letters_whole() { let f = fold(&"é".repeat(100)); assert!(f.split("\r\n").all(|l| l.len() <= 75) && f.replace("\r\n ", "").trim_end().chars().count() == 100); } }
