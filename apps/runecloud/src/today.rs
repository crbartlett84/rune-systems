//! The few things that need someone, in one list, and what they said about each.
use crate::{focus::Lens, inventory::{Inventory, Knowns}, safety::{Group, Turn}, drift::Drift, watch::What};
use serde::{Deserialize, Serialize};
use std::{collections::{BTreeMap, hash_map::DefaultHasher}, hash::{Hash, Hasher}};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub enum Rank { Now, Soon, Look }
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Go { Watch, Security, Blind, Ends, Drift, Costs, Clean, Changes, Across, Comply, Exit, Sunset, Names }
/// One thing to do. Its key changes when what it says changes, so something that was put away comes back if it's different.
#[derive(Debug, Clone, PartialEq)] pub struct Item { pub key: String, pub rank: Rank, pub title: String, pub why: String, pub go: Go, /** What to open in the inventory, if it's one thing. */ pub id: String }
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)] pub enum Said { #[default] Done, Later, With }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Held { pub said: Said, /** Until when it's put off. */ pub until: i64, pub who: String, pub at: i64, pub title: String }
pub type Holds = BTreeMap<String, Held>;
const DAY: i64 = 86_400;
fn mark(l: impl Iterator<Item = impl Hash>) -> String { let mut n: Vec<u64> = l.map(|x| { let mut h = DefaultHasher::new(); x.hash(&mut h); h.finish() }).collect(); n.sort(); let mut h = DefaultHasher::new(); n.hash(&mut h); format!("{:016x}", h.finish()) }
fn some(n: usize, w: &str) -> String { if n == 1 { format!("1 {w}") } else { format!("{n} {w}s") } }
fn first(l: &[String]) -> String { let mut t = l.iter().take(3).cloned().collect::<Vec<_>>().join(", "); if l.len() > 3 { t += &format!(" and {} more", l.len() - 3); } t }

/// What the inventory says needs someone. Changes and machines on their way are added by whoever knows about those.
pub fn items(v: &Inventory, lens: &Lens, safety: &[Group], d: &Drift, known: &Knowns, now: i64) -> Vec<Item> {
    let mut o = vec![]; let mut put = |rank, key: String, title: String, why: String, go, id: &str| o.push(Item { key, rank, title, why, go, id: id.into() });
    for n in v.health.now().filter(|n| n.kind == What::Outage && (n.subs.is_empty() || n.subs.iter().any(|s| lens.sub(s)))) { put(Rank::Now, format!("outage {}", n.id), if n.service.is_empty() { format!("Azure outage: {}", n.title) } else { format!("{}: {}", n.service, n.title) }, if n.public { "On Azure's status page, for everyone".into() } else if !n.service.is_empty() { "A Microsoft 365 incident".into() } else { format!("Affects {}", first(&n.subs.iter().map(|s| v.sub_name(s)).collect::<Vec<_>>())) }, Go::Watch, ""); }
    for g in safety.iter().filter(|g| g.turn == Turn::Now) { let l: Vec<String> = g.items.iter().map(|i| i.name.clone()).collect(); put(Rank::Now, format!("safety {} {}", g.title, mark(g.items.iter().map(|i| &i.id))), g.title.clone(), format!("Security: {}", first(&l)), Go::Security, ""); }
    for e in &v.ends { let Some(at) = e.at.filter(|_| !e.off) else { continue }; let left = (at - now).div_euclid(DAY); if !(-30..14).contains(&left) { continue; } let on = v.things.iter().find(|x| x.name == e.on && x.sub == e.sub && !x.name.is_empty()); if on.is_some_and(|x| !lens.holds(&x.id)) || on.is_none() && !e.sub.is_empty() && !lens.sub(&e.sub) { continue; }
        put(if left < 3 { Rank::Now } else { Rank::Soon }, format!("ends {} {} {} {at}", e.what, e.on, e.name), format!("{} {}", e.name, match left { ..-1 => format!("ended {} days ago", -left), -1 => "ended yesterday".into(), 0 => "ends today".into(), 1 => "ends tomorrow".into(), n => format!("ends in {n} days") }), if on.is_some() { format!("{} in {}", e.what, e.on) } else { e.what.clone() }, Go::Ends, on.map_or("", |x| &x.id)); }
    if !d.hand.is_empty() { put(Rank::Soon, format!("hand {}", mark(d.hand.iter().map(|h| (&h.id, h.at)))), format!("{} changed by hand", some(d.hand.len(), "thing")), format!("Terraform would undo it: {}", first(&d.hand.iter().map(|h| h.name.clone()).collect::<Vec<_>>())), Go::Drift, ""); }
    if !d.gone.is_empty() { put(Rank::Soon, format!("gone {}", mark(d.gone.iter().map(|h| &h.id))), format!("{} gone from Azure, still in Terraform", some(d.gone.len(), "thing")), format!("The next apply would make it again, empty: {}", first(&d.gone.iter().map(|g| g.id.rsplit('/').next().unwrap_or("").to_string()).collect::<Vec<_>>())), Go::Drift, ""); }
    for b in v.costs.budgets.iter().filter(|b| lens.sub(&b.sub) && b.limit > 0.) { let over = b.spent > b.limit; let soon = b.forecast.is_some_and(|f| f > b.limit); if over || soon { put(if over { Rank::Soon } else { Rank::Look }, format!("budget {} {} {over} {}", b.sub, b.name, v.costs.today.first_of_month()), format!("The budget {} {}", b.name, if over { "is used up" } else { "will run over" }), format!("{} of {} in {}", crate::costs::cash(b.spent, &b.cur), crate::costs::cash(b.limit, &b.cur), v.sub_name(&b.sub)), Go::Costs, ""); } }
    let blind: Vec<_> = v.blind().into_iter().filter(|b| b.iter().any(|r| Inventory::open_gap(r, known)) && lens.touches(&b[0].id)).collect(); if !blind.is_empty() { put(Rank::Look, format!("blind {}", mark(blind.iter().map(|b| (&b[0].id, b[0].how.map(|h| h.word()))))), format!("{} to look at", some(blind.len(), "blind spot")), format!("Couldn't be fully read: {}", first(&blind.iter().map(|b| b[0].name.clone()).collect::<Vec<_>>())), Go::Blind, ""); }
    o
}
/// What's left to do, what's put off, and what's with someone. The most pressing first.
pub fn sort(mut l: Vec<Item>, h: &Holds, now: i64) -> (Vec<Item>, Vec<(Item, Held)>, Vec<(Item, Held)>) { l.sort_by_key(|i| i.rank); let (mut due, mut later, mut with) = (vec![], vec![], vec![]); for i in l { match h.get(&i.key) { None => due.push(i), Some(x) => match x.said { Said::Done => {} Said::Later if x.until <= now => due.push(i), Said::Later => later.push((i, x.clone())), Said::With => with.push((i, x.clone())) } } } (due, later, with) }
/// Forgets what was said about things that haven't been true for a while.
pub fn tidy(h: &mut Holds, l: &[Item], now: i64) { h.retain(|k, x| now - x.at.max(x.until) < 60 * DAY || l.iter().any(|i| i.key == *k)); }

#[cfg(test)] mod tests {
    use super::*; use crate::inventory::Ends;
    fn it(k: &str, r: Rank) -> Item { Item { key: k.into(), rank: r, title: k.into(), why: String::new(), go: Go::Blind, id: String::new() } }
    #[test] fn what_was_put_away_comes_back_when_it_should() {
        let mut h = Holds::new(); h.insert("a".into(), Held { said: Said::Done, at: 100, ..Default::default() }); h.insert("b".into(), Held { said: Said::Later, until: 500, at: 100, ..Default::default() }); h.insert("c".into(), Held { said: Said::With, who: "Sam".into(), at: 100, ..Default::default() });
        let l = vec![it("d", Rank::Look), it("a", Rank::Now), it("b", Rank::Now), it("c", Rank::Now)]; let (due, later, with) = sort(l.clone(), &h, 200); assert_eq!((due.len(), later.len(), with[0].1.who.as_str()), (1, 1, "Sam")); let (due, later, _) = sort(l.clone(), &h, 500); assert!(due[0].key == "b" && due.len() == 2 && later.is_empty());
        tidy(&mut h, &l[1..2], 100 + 90 * DAY); assert!(h.len() == 1 && h.contains_key("a"));
    }
    #[test] fn only_what_is_close_is_on_it() {
        let now = 1_800_000_000; let e = |n: &str, d: i64| Ends { what: "App secret".into(), name: n.into(), on: "App registrations".into(), at: Some(now + d * DAY + 10), ..Default::default() }; let v = Inventory { ends: vec![e("old", -40), e("gone", -3), e("near", 1), e("soon", 13), e("far", 20)], ..Default::default() }; let l = items(&v, &Lens::default(), &[], &Drift::default(), &Default::default(), now); assert_eq!(l.iter().map(|i| (i.title.as_str(), i.rank)).collect::<Vec<_>>(), [("gone ended 3 days ago", Rank::Now), ("near ends tomorrow", Rank::Now), ("soon ends in 13 days", Rank::Soon)]);
        // One more thing, and a line that was done is there again.
        let d = |n: usize| Drift { hand: (0..n).map(|k| crate::drift::Hand { id: format!("/x/{k}"), at: 5, ..Default::default() }).collect(), ..Default::default() }; let k = |n| items(&Inventory::default(), &Lens::default(), &[], &d(n), &Default::default(), now)[0].key.clone(); assert_ne!(k(1), k(2)); assert_eq!(k(2), k(2));
    }
}
