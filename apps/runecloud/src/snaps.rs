//! What was there on a day, and what's different between two days.
//! Something that's gone from the list was only deleted if RuneCloud could look where it used to be.
use crate::{drift, inventory::{Change, Inventory, Thing, top}, plan};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashMap}, io::{Read, Write}};

/// How many days are all kept. After that, the first of each month is, for two years.
pub const DAYS: i64 = 90;
/// A day in a few numbers, for looking along a year without opening every file.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Day { pub day: String, pub at: i64, pub tenant: String, pub things: usize, pub blind: usize, /** Machines with no working backup. None if that couldn't be told. */ pub bare: Option<usize>, pub open: usize, pub orphans: usize, /** This month so far and where it's heading, by currency. */ pub cost: BTreeMap<String, (f64, Option<f64>)> }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Snap { pub day: Day, pub who: String, pub subs: Vec<(String, String)>, pub things: Vec<Thing>, /** Places that couldn't be fully listed: what, and its ID. */ pub unread: Vec<(String, String)> }
pub fn today() -> String { jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d").to_string() }
pub fn take(v: &Inventory, day: String, orphans: usize) -> Snap {
    let backs = crate::moves::backups(v, v.at); let told = v.reads.iter().any(|r| r.what == "Backups" && r.how.is_none()); let cost = v.costs.currencies().into_iter().map(|c| { let s = v.costs.sums(&c); (c, (s.now, s.pace)) }).collect();
    let things = v.things.iter().map(|x| { let mut x = x.clone(); x.props = plan::hush(&x.props); x }).collect(); let unread = v.gaps().filter(|g| g.what == "Resources" || g.what == "Subscription" || g.what == "Subscriptions").map(|g| (g.what.clone(), g.id.clone())).collect();
    Snap { day: Day { day, at: v.at, tenant: v.tenant.clone(), things: v.things.len(), blind: v.blind().len(), bare: told.then(|| backs.iter().filter(|b| b.kind.ends_with("virtualmachines") && !matches!(b.state, crate::moves::State::Good | crate::moves::State::Waiting)).count()), open: crate::watch::exposed(v).len(), orphans, cost }, who: v.who.clone(), subs: v.subs.iter().map(|s| (s.id.clone(), s.name.clone())).collect(), things, unread }
}
pub fn pack(s: &Snap) -> Result<Vec<u8>, String> { let mut z = flate2::write::GzEncoder::new(vec![], flate2::Compression::default()); serde_json::to_writer(&mut z, s).map_err(|e| e.to_string())?; z.flush().and_then(|_| z.finish()).map_err(|e| e.to_string()) }
pub fn unpack(b: &[u8]) -> Result<Snap, String> { let mut t = vec![]; flate2::read::GzDecoder::new(b).take(2 << 30).read_to_end(&mut t).map_err(|e| format!("It's damaged: {e}"))?; serde_json::from_slice(&t).map_err(|_| "It makes no sense. A newer RuneCloud may have made it.".into()) }
/// The days that have had their time.
pub fn old(days: &[Day], today: &str) -> Vec<String> { let Ok(t) = today.parse::<jiff::civil::Date>() else { return vec![] }; let mut firsts: HashMap<String, &str> = HashMap::new(); for d in days { let e = firsts.entry(d.day.get(..7).unwrap_or("").into()).or_insert(&d.day); if d.day.as_str() < *e { *e = &d.day; } } days.iter().filter(|d| { let Ok(x) = d.day.parse::<jiff::civil::Date>() else { return false }; let age = (t - x).get_days() as i64; age > 730 || age > DAYS && firsts.get(d.day.get(..7).unwrap_or("")) != Some(&d.day.as_str()) }).map(|d| d.day.clone()).collect() }

#[derive(Debug, Clone, PartialEq)] pub struct Moved { pub id: String, pub name: String, pub kind: String, pub group: String, pub sub: String, pub props: Vec<(String, String, String)>, /** Who, and with what, if Azure said. */ pub who: Vec<(String, String, i64)> }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Diff { pub from: Day, pub to: Day, pub new: Vec<Moved>, pub gone: Vec<Moved>, pub changed: Vec<Moved>, /** Not in the older one, which couldn't see there. */ pub shown: Vec<Moved>, /** Not in the newer one, which can't. */ pub hidden: Vec<Moved>, pub same: usize }
fn blindfold(s: &Snap, x: &Thing) -> bool { !s.subs.iter().any(|(i, _)| *i == x.sub) || s.unread.iter().any(|(w, id)| w == "Resources" && id == "resources" || w == "Subscriptions" || id.starts_with(&format!("/subscriptions/{}", x.sub))) }
/// Settings laid flat. A list of named things goes by their names, so putting them in another order isn't a change.
pub(crate) fn flat(v: &Value) -> BTreeMap<String, String> {
    fn go(v: &Value, at: String, o: &mut BTreeMap<String, String>) { match v { Value::Object(m) => for (k, x) in m { go(x, if at.is_empty() { k.clone() } else { format!("{at}.{k}") }, o); }, Value::Array(a) if a.iter().all(|x| !x.is_object() && !x.is_array()) => { let mut l: Vec<String> = a.iter().map(show).collect(); l.sort(); if !l.is_empty() { o.insert(at, l.join(", ")); } } Value::Array(a) => for (i, x) in a.iter().enumerate() { let k = x["name"].as_str().map(String::from).or_else(|| x["id"].as_str().and_then(|i| i.rsplit('/').next()).map(String::from)).unwrap_or_else(|| i.to_string()); go(x, format!("{at}[{k}]"), o); }, Value::Null => {} x => { o.insert(at, show(x)); } } }
    fn show(v: &Value) -> String { v.as_str().map_or_else(|| v.to_string(), String::from) }
    let mut o = BTreeMap::new(); go(v, String::new(), &mut o); o
}
pub fn compare(a: &Snap, b: &Snap, log: &[Change]) -> Diff {
    let mut o = Diff { from: a.day.clone(), to: b.day.clone(), ..Default::default() }; let (old, now): (HashMap<&str, &Thing>, HashMap<&str, &Thing>) = (a.things.iter().map(|x| (x.id.as_str(), x)).collect(), b.things.iter().map(|x| (x.id.as_str(), x)).collect()); let mut by: HashMap<String, Vec<&Change>> = HashMap::new(); for c in log.iter().filter(|c| c.at >= a.day.at - 3600 && c.at <= b.day.at + 3600) { by.entry(top(&c.target).and_then(|t| t.2).unwrap_or_else(|| c.target.clone())).or_default().push(c); }
    let line = |x: &Thing, props: Vec<(String, String, String)>, k: &[&str]| { let mut who: Vec<(String, String, i64)> = vec![]; for c in by.get(&x.id).into_iter().flatten().filter(|c| k.contains(&c.kind.as_str()) && !c.by.is_empty()) { if !who.iter().any(|w| w.0 == c.by) { who.push((c.by.clone(), c.with.clone(), c.at)); } } Moved { id: x.id.clone(), name: x.name.clone(), kind: x.kind.clone(), group: x.group.clone(), sub: x.sub.clone(), props, who } };
    for x in &b.things { match old.get(x.id.as_str()) { None => if blindfold(a, x) { o.shown.push(line(x, vec![], &[])) } else { o.new.push(line(x, vec![], &["Create"])) }, Some(w) => { let mut p = vec![]; let (f, g) = (flat(&w.props), flat(&x.props)); for k in f.keys().chain(g.keys().filter(|k| !f.contains_key(*k))) { let (s, t) = (f.get(k), g.get(k)); if s != t && !drift::quiet(&format!("properties.{k}")) { let e = |v: Option<&String>| v.map_or(String::new(), |v| v.chars().take(300).collect()); p.push((k.clone(), e(s), e(t))); } }
        for k in w.tags.keys().chain(x.tags.keys().filter(|k| !w.tags.contains_key(*k))) { let (s, t) = (w.tags.get(k), x.tags.get(k)); if s != t && !k.starts_with("hidden-") { p.push((format!("tag {k}"), s.cloned().unwrap_or_default(), t.cloned().unwrap_or_default())); } } if w.sku != x.sku && !w.sku.is_empty() && !x.sku.is_empty() { p.push(("size".into(), w.sku.clone(), x.sku.clone())); } if p.is_empty() { o.same += 1; } else { o.changed.push(line(x, p, &["Update"])); } } } }
    for x in &a.things { if !now.contains_key(x.id.as_str()) { if blindfold(b, x) { o.hidden.push(line(x, vec![], &[])) } else { o.gone.push(line(x, vec![], &["Delete"])) } } }
    for l in [&mut o.new, &mut o.gone, &mut o.changed, &mut o.shown, &mut o.hidden] { l.sort_by(|a, b| (&a.kind, &a.name).cmp(&(&b.kind, &b.name))); } o
}
/// The same thing as a table, for a spreadsheet.
pub fn table(d: &Diff, sub: impl Fn(&str) -> String) -> String { let mut o = format!("What\tName\tKind\tResource group\tSubscription\tSetting\tOn {}\tOn {}\tWho\n", d.from.day, d.to.day); for (w, l) in [("New", &d.new), ("Deleted", &d.gone), ("Changed", &d.changed), ("Seen for the first time", &d.shown), ("Can't be seen any more", &d.hidden)] { for x in l { let who = x.who.iter().map(|w| w.0.as_str()).collect::<Vec<_>>().join(", "); let head = format!("{w}\t{}\t{}\t{}\t{}", x.name, crate::inventory::kind_word(&x.kind), x.group, sub(&x.sub)); let c = |s: &str| { let s = s.replace(['\t', '\n', '\r'], " "); if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s } }; if x.props.is_empty() { o += &format!("{head}\t\t\t\t{who}\n"); } for (k, a, b) in &x.props { o += &format!("{head}\t{k}\t{}\t{}\t{who}\n", c(a), c(b)); } } } o }

#[cfg(test)] mod tests {
    use super::*; use serde_json::json;
    const S: &str = "11111111-aaaa-4000-8000-000000000001"; const T: &str = "11111111-aaaa-4000-8000-000000000002";
    fn x(s: &str, n: &str, p: Value) -> Thing { Thing { id: format!("/subscriptions/{s}/resourcegroups/g/providers/microsoft.x/y/{n}"), name: n.into(), kind: "microsoft.x/y".into(), sub: s.into(), props: p, ..Default::default() } }
    fn snap(t: Vec<Thing>, subs: &[&str]) -> Snap { Snap { things: t, subs: subs.iter().map(|s| (s.to_string(), s.to_string())).collect(), ..Default::default() } }
    fn n(l: &[Moved]) -> Vec<&str> { l.iter().map(|m| m.name.as_str()).collect() }
    #[test] fn gone_is_not_the_same_as_unseen() {
        let a = snap(vec![x(S, "a", json!({ "rules": [{ "name": "one", "port": 1 }, { "name": "two", "port": 2 }], "ips": ["1", "2"], "provisioningState": "Updating" })), x(S, "b", json!({ "k": 1 })), x(S, "del", json!({})), x(T, "far", json!({}))], &[S, T]); let mut b = snap(vec![x(S, "a", json!({ "rules": [{ "name": "two", "port": 2 }, { "name": "one", "port": 1 }], "ips": ["2", "1"], "provisioningState": "Succeeded" })), x(S, "b", json!({ "k": 2, "l": true })), x(S, "add", json!({}))], &[S]);
        let d = compare(&a, &b, &[]); assert_eq!((n(&d.new), n(&d.gone), n(&d.hidden), n(&d.changed), d.same), (vec!["add"], vec!["del"], vec!["far"], vec!["b"], 1)); assert_eq!(d.changed[0].props, [("k".into(), "1".into(), "2".into()), ("l".into(), "".into(), "true".into())]);
        // Going the other way, what couldn't be seen before isn't called new.
        let d = compare(&b, &a, &[]); assert_eq!((n(&d.new), n(&d.shown), n(&d.gone)), (vec!["del"], vec!["far"], vec!["add"]));
        // And when the listing itself was cut short, nothing is called deleted at all.
        b.unread = vec![("Resources".into(), "resources".into())]; assert!(compare(&a, &b, &[]).gone.is_empty()); b.unread = vec![("Resources".into(), format!("/subscriptions/{S}"))]; assert!(compare(&a, &b, &[]).gone.is_empty());
        assert!(table(&compare(&a, &b, &[]), |s| s.into()).lines().count() > 3);
    }
    #[test] fn packs_and_forgets() { let a = snap(vec![x(S, "a", json!({ "k": "v".repeat(5000) }))], &[S]); let p = pack(&a).unwrap(); assert!(p.len() < 600); assert_eq!(unpack(&p).unwrap(), a); assert!(unpack(&p[..20]).is_err() && unpack(b"nope").is_err());
        let d = |s: &str| Day { day: s.into(), ..Default::default() }; let days = [d("2024-01-02"), d("2026-06-03"), d("2026-06-04"), d("2026-07-01"), d("2026-12-01"), d("2026-12-28")]; assert_eq!(old(&days, "2026-12-29"), ["2024-01-02", "2026-06-04"]); }
}
