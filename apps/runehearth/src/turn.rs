//! When something that repeats comes round again, and whose turn it is.
use jiff::{ToSpan, civil::Date};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Unit { Day, Week, Month, Year }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Repeat { pub every: u32, pub unit: Unit, /** For weeks: which days, Monday 1 to Sunday 7. */ #[serde(default)] pub days: Vec<i8>, /** Count from the day it was done, not the day it was due. */ #[serde(default)] pub from_done: bool, /** People who take it in turns. */ #[serde(default)] pub turns: Vec<i64>, /** Day of the month to come back to, so the 31st doesn't become the 28th for good. */ #[serde(default)] pub day: Option<i8> }

impl Repeat {
    pub fn check(&mut self, due: Option<Date>) -> Result<(), String> { if !(1..=999).contains(&self.every) { return Err("Repeat every 1 to 999.".into()); } self.days.retain(|d| (1..=7).contains(d)); self.days.sort(); self.days.dedup(); if self.unit != Unit::Week { self.days.clear(); } self.turns.truncate(20); if matches!(self.unit, Unit::Month | Unit::Year) { if let Some(d) = due && self.day.is_none_or(|k| k.min(d.days_in_month()) != d.day()) { self.day = Some(d.day()); } } else { self.day = None; } Ok(()) }
    fn step(&self, d: Date, n: i64) -> Option<Date> {
        let k = self.every as i64 * n; let x = match self.unit { Unit::Day => d.checked_add(k.days()), Unit::Week => d.checked_add(k.weeks()), Unit::Month => d.checked_add(k.months()), Unit::Year => d.checked_add(k.years()) }.ok()?;
        Some(match self.day { Some(day) if matches!(self.unit, Unit::Month | Unit::Year) => x.with().day(day.clamp(1, x.days_in_month())).build().ok()?, _ => x })
    }
    /// The next time, after it was due and after it was done.
    pub fn next(&self, due: Option<Date>, done: Date) -> Option<Date> {
        let from = match due { Some(d) if !self.from_done => d, _ => done };
        if self.unit == Unit::Week && !self.days.is_empty() { let monday = |d: Date| d.checked_sub((d.weekday().to_monday_zero_offset() as i64).days()).ok(); let (first, mut d, after) = (monday(from)?, from, from.max(if self.from_done { from } else { done })); for _ in 0..(self.every as i64 * 7 + 3700) { d = d.tomorrow().ok()?; if d > after && self.days.contains(&d.weekday().to_monday_one_offset()) && ((monday(d)? - first).get_days() / 7) as u32 % self.every == 0 { return Some(d); } } return None; }
        // Jump close first, so a daily thing nobody has touched for years doesn't take thousands of steps.
        let gap = (done - from).get_days().max(0) as i64; let about = self.every as i64 * match self.unit { Unit::Day => 1, Unit::Week => 7, Unit::Month => 32, Unit::Year => 367 }; let mut n = (gap / about).max(1); loop { let x = self.step(from, n)?; if x > done && x > from { return Some(x); } n += 1; }
    }
    pub fn whose(&self, now: &[i64]) -> Option<i64> { if self.turns.is_empty() { return None; } let at = now.first().and_then(|n| self.turns.iter().position(|t| t == n)); Some(self.turns[at.map_or(0, |i| (i + 1) % self.turns.len())]) }
}
#[cfg(test)]
mod tests { use super::*; use jiff::civil::date;
    fn r(every: u32, unit: Unit) -> Repeat { Repeat { every, unit, days: vec![], from_done: false, turns: vec![], day: None } }
    #[test] fn done_late_skips_what_was_missed() { assert_eq!(r(1, Unit::Week).next(Some(date(2026, 12, 7)), date(2026, 12, 28)), Some(date(2027, 1, 4))); }
    #[test] fn done_early_keeps_its_day() { assert_eq!(r(1, Unit::Week).next(Some(date(2026, 12, 28)), date(2026, 12, 26)), Some(date(2027, 1, 4))); }
    #[test] fn the_31st_comes_back() { let mut x = r(1, Unit::Month); x.check(Some(date(2027, 1, 31))).unwrap(); let f = x.next(Some(date(2027, 1, 31)), date(2027, 1, 31)).unwrap(); assert_eq!(f, date(2027, 2, 28)); x.check(Some(f)).unwrap(); assert_eq!(x.next(Some(f), f), Some(date(2027, 3, 31))); }
    #[test] fn leap_day() { let mut x = r(1, Unit::Year); x.check(Some(date(2028, 2, 29))).unwrap(); assert_eq!(x.next(Some(date(2028, 2, 29)), date(2028, 2, 29)), Some(date(2029, 2, 28))); assert_eq!(x.next(Some(date(2031, 2, 28)), date(2031, 2, 28)), Some(date(2032, 2, 29))); }
    #[test] fn from_when_it_was_done() { let mut x = r(3, Unit::Month); x.from_done = true; x.check(None).unwrap(); assert_eq!(x.next(Some(date(2026, 10, 1)), date(2026, 12, 28)), Some(date(2027, 3, 28))); }
    #[test] fn bins_mondays_and_thursdays() { let mut x = r(1, Unit::Week); x.days = vec![1, 4]; assert_eq!(x.next(Some(date(2026, 12, 28)), date(2026, 12, 28)), Some(date(2026, 12, 31))); assert_eq!(x.next(Some(date(2026, 12, 31)), date(2026, 12, 31)), Some(date(2027, 1, 4))); x.every = 2; assert_eq!(x.next(Some(date(2026, 12, 31)), date(2026, 12, 31)), Some(date(2027, 1, 11))); }
    #[test] fn forgotten_for_years() { assert_eq!(r(1, Unit::Day).next(Some(date(1990, 1, 1)), date(2026, 12, 28)), Some(date(2026, 12, 29))); }
    #[test] fn turns_go_round() { let mut x = r(1, Unit::Week); x.turns = vec![3, 5, 9]; assert_eq!(x.whose(&[5]), Some(9)); assert_eq!(x.whose(&[9]), Some(3)); assert_eq!(x.whose(&[]), Some(3)); }
}
