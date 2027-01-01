//! Days when one service cost far more than it usually does, and what may be behind it.
use crate::{costs::{Costs, cash}, inventory::Inventory};
use jiff::{ToSpan, civil::Date};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// What counts as a jump: a share above the usual day, and an amount.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Want { pub rise: u32, pub least: f64 }
impl Default for Want { fn default() -> Self { Self { rise: 50, least: 50. } } }
#[derive(Debug, Clone, PartialEq)] pub struct Spike { pub sub: String, pub service: String, pub cur: String, /** The first day of it. */ pub from: Date, pub days: usize, /** A day, before it began. */ pub usual: f64, pub top: f64, /** What it came to above the usual. */ pub extra: f64, /** It still cost that much on the last day that's in. */ pub on: bool }
impl Spike {
    pub fn key(&self) -> String { format!("{}|{}|{}|{}", self.sub, self.service, self.cur, self.from) }
    pub fn title(&self, v: &Inventory) -> String { format!("{} in {} {} {} on {}", self.service, v.sub_name(&self.sub), if self.usual < 0.01 { "started costing" } else { "jumped to" }, cash(self.top, &self.cur), self.from.strftime("%-d %B")) }
    pub fn text(&self) -> String { format!("{} {} above that{}.", if self.usual < 0.01 { "It cost nothing in the two weeks before.".into() } else { format!("It's usually about {} a day.", cash(self.usual, &self.cur)) }, cash(self.extra, &self.cur), if self.days > 1 { format!(", over {} days{}", self.days, if self.on { " so far" } else { "" }) } else { String::new() }) }
}
const BACK: i64 = 14; const LONG: usize = 14;
fn mid(l: &[f64]) -> f64 { let mut l = l.to_vec(); l.sort_by(f64::total_cmp); let n = l.len(); if n == 0 { 0. } else if n % 2 == 1 { l[n / 2] } else { (l[n / 2 - 1] + l[n / 2]) / 2. } }
/// The ones that began in the last ten days that are fully counted. The newest first.
pub fn look(c: &Costs, w: Want) -> Vec<Spike> {
    let Ok(upto) = c.today.checked_sub(2.days()) else { return vec![] }; let Some(start) = c.today.first_of_month().yesterday().ok().map(|d| d.first_of_month()) else { return vec![] }; let mut m: BTreeMap<(&str, &str, &str), BTreeMap<Date, f64>> = BTreeMap::new(); let mut whole: BTreeMap<&str, Date> = BTreeMap::new();
    for d in &c.days { if d.day > upto { continue; } *m.entry((&d.sub, &d.service, &d.cur)).or_default().entry(d.day).or_default() += d.money; let e = whole.entry(&d.sub).or_insert(d.day); *e = (*e).min(d.day); }
    let mut o = vec![]; let share = 1. + f64::from(w.rise) / 100.;
    for ((sub, service, cur), l) in &m {
        // A subscription that only came into view lately has no usual to compare with.
        let first = whole[sub].max(start); let at = |d: Date| l.get(&d).copied().unwrap_or(0.); let mut run: Option<(Spike, Vec<f64>)> = None; let mut d = first;
        while d <= upto {
            let money = at(d); let base: Vec<f64> = match &run { Some((_, b)) => b.clone(), None => (1..=BACK).filter_map(|n| d.checked_sub(n.days()).ok()).filter(|x| *x >= first).map(at).collect() }; let usual = mid(&base); let wobble = 1.4826 * mid(&base.iter().map(|x| (x - usual).abs()).collect::<Vec<_>>());
            // The same day of the week, or about a month ago, cost as much: that's a habit and not a jump.
            let before = |n: i64| d.checked_sub(n.days()).ok().filter(|x| *x >= first).map(at); let habit = run.is_none() && ([7, 14].iter().any(|n| before(*n).is_some_and(|x| x * 1.2 >= money)) || (28..=33).any(|n| before(n).is_some_and(|x| x * 1.25 >= money)));
            let hot = base.len() >= 7 && money - usual >= w.least && money > usual * share && money > usual + 4. * wobble && !habit;
            if hot { let (s, _) = run.get_or_insert_with(|| (Spike { sub: sub.to_string(), service: service.to_string(), cur: cur.to_string(), from: d, days: 0, usual, top: 0., extra: 0., on: false }, base)); s.days += 1; s.top = s.top.max(money); s.extra += money - usual; s.on = d == upto; }
            // After two weeks it's the new usual.
            if run.as_ref().is_some_and(|(s, _)| !hot || s.days >= LONG) && let Some((s, _)) = run.take() { o.push(s); }
            let Ok(n) = d.tomorrow() else { break }; d = n;
        } if let Some((s, _)) = run { o.push(s); }
    }
    o.retain(|s| upto.since(s.from).is_ok_and(|n| n.get_days() < 10)); o.sort_by(|a, b| b.from.cmp(&a.from).then(b.extra.total_cmp(&a.extra))); o
}
/// What may be behind it: things of that service that cost more than last month, and changes around then. An ID, and what to say.
pub fn behind(v: &Inventory, s: &Spike) -> Vec<(String, String)> {
    let c = &v.costs; let month = c.today.first_of_month(); let last = |id: &str| id.rsplit('/').next().unwrap_or("").to_string(); let mut m: BTreeMap<&str, (f64, f64)> = BTreeMap::new(); for r in c.rows.iter().filter(|r| r.sub == s.sub && r.service == s.service && r.cur == s.cur && r.id.starts_with('/')) { let e = m.entry(&r.id).or_default(); if r.month == month { e.0 += r.money; } else { e.1 += r.money; } }
    let near = |at: i64| jiff::Timestamp::from_second(at).is_ok_and(|t| { let d = t.to_zoned_datetime(jiff::tz::TimeZone::UTC).date(); s.from.since(d).is_ok_and(|n| (-1..=3).contains(&n.get_days())) }); let mut o: Vec<(String, String)> = vec![];
    for x in v.changes.iter().filter(|x| x.kind != "Delete" && near(x.at) && m.contains_key(x.target.as_str())) { if o.iter().any(|y| y.0 == x.target) { continue; } o.push((x.target.clone(), format!("{} was {} {}", last(&x.target), if x.kind == "Create" { "made" } else { "changed" }, if x.by.is_empty() { "around then, by someone Azure didn't name".into() } else { format!("around then by {}", x.by) }))); }
    if c.today.day() >= 4 { let (dn, dl) = (f64::from(c.today.day() - 1), month.yesterday().map_or(30., |d| f64::from(d.days_in_month()))); let mut up: Vec<_> = m.iter().map(|(id, (a, b))| (*id, a / dn - b / dl, *b)).filter(|x| x.1 > s.extra / s.days.max(1) as f64 * 0.1 && !o.iter().any(|y| y.0 == x.0)).collect(); up.sort_by(|a, b| b.1.total_cmp(&a.1)); for (id, more, b) in up.into_iter().take(3) { o.push((id.into(), if b < 0.01 { format!("{} is new this month", last(id)) } else { format!("{} costs about {} a day more than last month", last(id), cash(more, &s.cur)) })); } }
    o.truncate(4); o
}

#[cfg(test)] mod tests {
    use super::*; use crate::costs::Day;
    fn c(l: &[(&str, f64)], usual: f64) -> Costs { let today: Date = "2026-12-20".parse().unwrap(); let mut days = vec![]; let mut d: Date = "2026-11-01".parse().unwrap(); while d <= today { let m = l.iter().find(|x| x.0 == d.to_string()).map_or(usual, |x| x.1); days.push(Day { sub: "s".into(), service: "VM".into(), day: d, money: m, cur: "CAD".into() }); d = d.tomorrow().unwrap(); } Costs { at: 1, today, days, ..Default::default() } }
    fn look_(l: &[(&str, f64)], usual: f64) -> Vec<Spike> { look(&c(l, usual), Want::default()) }
    #[test] fn a_jump_is_found_once() {
        let s = look_(&[("2026-12-15", 300.), ("2026-12-16", 320.)], 100.); assert_eq!(s.len(), 1); assert_eq!((s[0].from.to_string().as_str(), s[0].days, s[0].usual, s[0].top, s[0].extra, s[0].on), ("2026-12-15", 2, 100., 320., 420., false));
        // One that lasts keeps its first day, so it's news once.
        let l: Vec<(String, f64)> = (14..=20).map(|d| (format!("2026-12-{d}"), 250.)).collect(); let l: Vec<(&str, f64)> = l.iter().map(|x| (x.0.as_str(), x.1)).collect(); let s = look_(&l, 100.); assert_eq!((s.len(), s[0].days, s[0].on), (1, 5, true)); assert!(s[0].text().contains("over 5 days so far"));
        // The last two days are still being counted, and old ones aren't news.
        assert!(look_(&[("2026-12-19", 900.)], 100.).is_empty() && look_(&[("2026-11-25", 900.)], 100.).is_empty());
    }
    #[test] fn what_is_usual_is_not_a_jump() {
        assert!(look_(&[("2026-12-15", 140.)], 100.).is_empty()); assert!(look_(&[("2026-12-15", 40.)], 10.).is_empty(), "too little money"); assert!(look_(&[("2026-12-15", 300.), ("2026-12-08", 290.)], 100.).is_empty(), "every week"); assert!(look_(&[("2026-12-15", 300.), ("2026-11-15", 300.)], 100.).is_empty(), "every month");
        let s = look_(&[("2026-12-15", 80.)], 0.); assert!(s[0].usual == 0. && s[0].text().starts_with("It cost nothing")); assert_eq!(look(&c(&[("2026-12-15", 130.)], 100.), Want { rise: 25, least: 10. }).len(), 1);
        // A subscription seen for three days has nothing to compare with.
        let mut x = c(&[("2026-12-18", 900.)], 100.); x.days.retain(|d| d.day.to_string().as_str() >= "2026-12-15"); assert!(look(&x, Want::default()).is_empty());
    }
}
