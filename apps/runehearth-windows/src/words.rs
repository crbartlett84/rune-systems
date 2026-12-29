//! Days, times and other things in the words the web page uses.
use jiff::{Timestamp, civil::{Date, DateTime}, tz::TimeZone};
use serde_json::Value;

const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
const LONG: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

pub fn day(s: &str) -> Option<Date> { s.get(..10)?.parse().ok() }
pub fn days_between(a: Date, b: Date) -> i64 { a.until(b).map_or(0, |s| i64::from(s.get_days())) }
fn weekday(d: Date) -> &'static str { DAYS[d.weekday().to_monday_zero_offset() as usize] }
/// 6:30 PM, or 18:30 where the PC is set that way.
pub fn hour(h: i8, m: i8, h24: bool) -> String { if h24 { format!("{h:02}:{m:02}") } else { format!("{}:{m:02} {}", if h % 12 == 0 { 12 } else { h % 12 }, if h < 12 { "AM" } else { "PM" }) } }
/// The time in `2027-01-04T18:00`, if it has one.
pub fn clock(s: &str, h24: bool) -> Option<String> { let t: DateTime = s.get(..16)?.parse().ok()?; Some(hour(t.hour(), t.minute(), h24)) }
/// Today, Tomorrow, Thursday, Jan 15, and the time if there is one.
pub fn day_word(s: &str, today: Date, h24: bool) -> String {
    let Some(d) = day(s) else { return s.into() }; let n = days_between(today, d);
    let w = match n { 0 => "Today".into(), 1 => "Tomorrow".into(), -1 => "Yesterday".into(), 2..=6 => weekday(d).to_string(), _ => { let w = format!("{} {}", MONTHS[d.month() as usize - 1], d.day()); if d.year() == today.year() || n.abs() < 200 { w } else { format!("{w}, {}", d.year()) } } };
    match clock(s, h24) { Some(t) => format!("{w}, {t}"), None => w }
}
pub fn long_day(d: Date) -> String { format!("{}, {} {}", weekday(d), LONG[d.month() as usize - 1], d.day()) }
fn local(at: i64) -> DateTime { Timestamp::from_second(at).unwrap_or(Timestamp::UNIX_EPOCH).to_zoned_datetime(TimeZone::system()).datetime() }
pub fn ago(at: i64, now: i64) -> String {
    let d = now - at; let some = |n: i64, w: &str| format!("{n} {w} ago"); if d < 90 { "just now".into() } else if d < 5400 { some((d + 30) / 60, "min") } else if d < 129_600 { some((d + 1800) / 3600, "h") } else if d < 86_400 * 45 { some((d + 43_200) / 86_400, "days") } else { let t = local(at); format!("{} {}", MONTHS[t.month() as usize - 1], t.year()) }
}
/// When a message was sent: the time today, the day too before that.
pub fn sent(at: i64, now: i64, h24: bool) -> String { let (t, n) = (local(at), local(now)); let c = hour(t.hour(), t.minute(), h24); if t.date() == n.date() { c } else { format!("{}, {c}", day_word(&t.date().to_string(), n.date(), h24)) } }
pub fn money(n: f64) -> String {
    let s = if (n * 100.).round() % 100. == 0. { format!("{:.0}", n.abs()) } else { format!("{:.2}", n.abs()) }; let (w, end) = s.split_once('.').map_or((s.as_str(), String::new()), |(a, b)| (a, format!(".{b}")));
    let mut o = String::new(); for (i, c) in w.chars().enumerate() { if i > 0 && (w.len() - i).is_multiple_of(3) { o.push(','); } o.push(c); } format!("{}{o}{end}", if n < 0. { "-" } else { "" })
}
pub fn plural(n: usize, one: &str) -> String { if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") } }
pub fn initials(n: &str) -> String { n.split_whitespace().filter_map(|w| w.chars().next()).take(2).flat_map(char::to_uppercase).collect() }
/// What's left on a timer: 9:05, or 1:09:05.
pub fn left(ms: i64) -> String { let s = (ms.max(0) + 999) / 1000; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
pub fn repeat(r: &Value, name: impl Fn(i64) -> Option<String>) -> String {
    let n = r["every"].as_i64().unwrap_or(1); let u = r["unit"].as_str().unwrap_or("day"); let mut s = if n == 1 { format!("Every {u}") } else { format!("Every {n} {u}s") }; let list = |k: &str| r[k].as_array().cloned().unwrap_or_default();
    let d: Vec<_> = list("days").iter().filter_map(|d| DAYS.get((d.as_u64()? as usize).checked_sub(1)?).copied()).collect(); if !d.is_empty() { s += &format!(" on {}", d.join(", ")); } if r["from_done"] == true { s += ", counted from when it was done"; }
    let t: Vec<_> = list("turns").iter().filter_map(|i| name(i.as_i64()?)).collect(); if t.len() > 1 { s += &format!(". {} take turns", t.join(", then ")); } s
}
/// The weather code in a word, and which kind of picture it needs.
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Sky { Sun, Part, Cloud, Fog, Rain, Snow, Storm }
pub fn sky(code: i64) -> (Sky, &'static str) { match code { 0 | 1 => (Sky::Sun, "Clear"), 2 => (Sky::Part, "Some cloud"), 3 => (Sky::Cloud, "Cloudy"), 45 | 48 => (Sky::Fog, "Fog"), 71..=77 | 85 | 86 => (Sky::Snow, "Snow"), 95..=99 => (Sky::Storm, "Thunder"), 51..=67 | 80..=82 => (Sky::Rain, "Rain"), _ => (Sky::Cloud, "") } }
pub fn degrees(n: &Value) -> String { n.as_f64().map_or(String::new(), |n| { let r = n.round() as i64; format!("{}{}°", if r < 0 { "−" } else { "" }, r.abs()) }) }

#[cfg(test)]
mod tests {
    use super::*; use serde_json::json;
    #[test] fn days() {
        let t = day("2026-12-28").unwrap(); for (s, w) in [("2026-12-28", "Today"), ("2026-12-29", "Tomorrow"), ("2026-12-27", "Yesterday"), ("2026-12-31", "Thursday"), ("2027-01-03", "Sunday"), ("2027-01-04", "Jan 4"), ("2026-12-26", "Dec 26"), ("2028-01-15", "Jan 15, 2028"), ("2026-12-29T18:00", "Tomorrow, 6:00 PM"), ("2026-12-28T00:05", "Today, 12:05 AM"), ("soon", "soon")] { assert_eq!(day_word(s, t, false), w); }
        assert_eq!(day_word("2026-12-28T18:00", t, true), "Today, 18:00"); assert_eq!(long_day(t), "Monday, December 28");
    }
    #[test] fn small_things() {
        for (n, w) in [(25.5, "25.50"), (1200., "1,200"), (-1234567.891, "-1,234,567.89"), (0., "0"), (999.999, "1,000")] { assert_eq!(money(n), w); } assert_eq!(left(540_000), "9:00"); assert_eq!(left(3_665_000), "1:01:05"); assert_eq!(left(-5), "0:00"); assert_eq!(left(59_001), "1:00"); assert_eq!(initials("robin von b"), "RV");
        assert_eq!(ago(0, 80), "just now"); assert_eq!(ago(0, 600), "10 min ago"); assert_eq!(ago(0, 86_400 * 3), "3 days ago"); assert_eq!(degrees(&json!(-2.4)), "−2°"); assert_eq!(degrees(&json!(-0.3)), "0°"); assert_eq!(degrees(&json!(null)), "");
        let n = |i| (i == 1).then(|| "Alex".to_string()).or((i == 2).then(|| "Sam".into())); assert_eq!(repeat(&json!({ "every": 2, "unit": "week", "days": [1, 4], "from_done": false, "turns": [1, 2] }), n), "Every 2 weeks on Monday, Thursday. Alex, then Sam take turns"); assert_eq!(repeat(&json!({ "every": 1, "unit": "month", "from_done": true }), n), "Every month, counted from when it was done");
    }
}
