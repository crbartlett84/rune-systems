//! What Azure has charged, where it went, and what's being paid for without being used.
use crate::{answer::{Answer, How, Ledger, Read, Spot, Trouble}, azure::Az, inventory::{Inventory, Sub, Thing}};
use jiff::{ToSpan as _, civil::Date};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, HashMap}, sync::Mutex, thread};

/// One thing's charges for one service in one month.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Cost { pub sub: String, pub id: String, pub service: String, /** The first of the month. */ pub month: Date, pub money: f64, pub cur: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Day { pub sub: String, pub service: String, pub day: Date, pub money: f64, pub cur: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Budget { pub sub: String, pub name: String, pub grain: String, pub limit: f64, pub spent: f64, pub forecast: Option<f64>, pub cur: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Costs { /** When it was read, in seconds. */ pub at: i64, pub today: Date, pub rows: Vec<Cost>, pub days: Vec<Day>, pub budgets: Vec<Budget>, pub reads: Vec<Read> }

const FIX: &str = "The Cost Management Reader role there. With an Enterprise or Customer Agreement, a billing administrator also has to let Azure users see charges.";
fn t(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
/// Azure counts its days in UTC.
pub fn today() -> Date { jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC).date() }
fn first(d: Date) -> Date { d.first_of_month() } fn before(d: Date) -> Date { first(first(d).yesterday().unwrap_or(d)) }
/// 20261229, "20261229" or "2026-12-01T00:00:00".
fn date(v: &Value) -> Option<Date> { let s = match v { Value::Number(n) => n.to_string(), Value::String(s) => s.clone(), _ => return None }; if s.len() == 8 { let n: i32 = s.parse().ok()?; return Date::new((n / 10000) as i16, (n / 100 % 100) as i8, (n % 100) as i8).ok(); } s.get(..10)?.parse().ok() }
fn cell<'a>(r: &'a BTreeMap<String, Value>, k: &str) -> &'a Value { r.get(k).unwrap_or(&Value::Null) }
fn money(r: &BTreeMap<String, Value>) -> Option<f64> { ["cost", "pretaxcost", "totalcost"].iter().find_map(|k| r.get(*k)?.as_f64()) }

/// Asks about every subscription. Azure only allows a few questions a minute, so with many this takes a while.
pub fn gather(z: &Az, subs: &[Sub], things: &[Thing], today: Date, say: impl Fn(String) + Sync) -> Costs {
    let mut c = Costs { at: jiff::Timestamp::now().as_second(), today, ..Default::default() }; let mut l = Ledger::default(); let spot = |w: &str, s: &Sub| Spot::new(w, &s.name, &format!("/subscriptions/{}", s.id)).sub(&s.id).fix(FIX); l.owe(subs.iter().flat_map(|s| ["Costs", "Costs by day", "Budgets"].map(|w| spot(w, s))));
    let time = json!({ "from": format!("{}T00:00:00Z", before(today)), "to": format!("{today}T23:59:59Z") }); let ask = |grain: &str, by: &[&str]| json!({ "type": "ActualCost", "timeframe": "Custom", "timePeriod": time, "dataset": { "granularity": grain, "aggregation": { "totalCost": { "name": "Cost", "function": "Sum" } }, "grouping": by.iter().map(|b| json!({ "type": "Dimension", "name": b })).collect::<Vec<_>>() } });
    let (months, days) = (ask("Monthly", &["ResourceId", "ServiceName"]), ask("Daily", &["ServiceName"])); let next = Mutex::new(subs.iter().enumerate()); let got = Mutex::new(vec![]);
    thread::scope(|s| for _ in 0..2.min(subs.len()) { s.spawn(|| while let Some((n, x)) = { let n = next.lock().unwrap().next(); n } { say(format!("Reading costs, {} of {}. Azure only answers a few of these a minute", n + 1, subs.len())); let p = format!("/subscriptions/{}/providers", x.id); let a = (z.cost(&x.id, &months), z.cost(&x.id, &days), z.arm(&format!("{p}/Microsoft.Consumption/budgets?api-version=2024-08-01"))); got.lock().unwrap().push((n, x, a)); }); });
    let mut got = got.into_inner().unwrap(); got.sort_by_key(|g| g.0);
    for (_, s, (m, d, b)) in got {
        let rows = l.open(spot("Costs", s), m); let n = rows.len(); let mut odd = 0; for r in &rows { match (money(r), date(cell(r, "billingmonth")).or(date(cell(r, "usagedate")))) { (Some(m), Some(at)) => c.rows.push(Cost { sub: s.id.clone(), id: t(cell(r, "resourceid")).to_lowercase(), service: t(cell(r, "servicename")), month: first(at), money: m, cur: t(cell(r, "currency")) }), _ => odd += 1 } }
        if odd > 0 { l.note(spot("Costs", s), Trouble::new(How::Partial, format!("{odd} of {n} lines didn't make sense, so they aren't counted."))); }
        // Nothing at all, with things running there, is more likely a gap than a gift.
        let there = things.iter().filter(|x| x.sub == s.id).count(); if n == 0 && there > 0 && !l.bad("Costs", &format!("/subscriptions/{}", s.id)) { l.note(spot("Costs", s), Trouble::new(How::Hidden, format!("Azure says it has cost nothing since {}, but there {} in it. That can be true. It can also mean the charges are hidden from you.", before(today), if there == 1 { "is 1 resource".into() } else { format!("are {there} resources") }))); }
        let rows = l.open(spot("Costs by day", s), d); let n = rows.len(); let mut odd = 0; for r in &rows { match (money(r), date(cell(r, "usagedate"))) { (Some(m), Some(at)) => c.days.push(Day { sub: s.id.clone(), service: t(cell(r, "servicename")), day: at, money: m, cur: t(cell(r, "currency")) }), _ => odd += 1 } } if odd > 0 { l.note(spot("Costs by day", s), Trouble::new(How::Partial, format!("{odd} of {n} lines didn't make sense, so they aren't counted."))); }
        for b in l.open(spot("Budgets", s), b) { let p = &b["properties"]; c.budgets.push(Budget { sub: s.id.clone(), name: t(&b["name"]), grain: t(&p["timeGrain"]), limit: p["amount"].as_f64().unwrap_or(0.), spent: p["currentSpend"]["amount"].as_f64().unwrap_or(0.), forecast: p["forecastSpend"]["amount"].as_f64(), cur: t(&p["currentSpend"]["unit"]) }); }
    }
    c.reads = l.close(); crate::logs::noted("Read the costs", &format!("{} subscriptions", subs.len()), &format!("{} questions asked, {} not answered in full", c.reads.len(), c.gaps().count())); c
}

#[derive(Debug, Clone, PartialEq)] pub enum By { Sub, Service, Group, Thing, Tag(String) }
/// One line of a breakdown.
#[derive(Debug, Clone, Default, PartialEq)] pub struct Slice { pub key: String, pub name: String, pub now: f64, pub last: f64, /** How fast it's being spent, against last month: 0.1 is ten percent faster. None if there was nothing last month. */ pub change: Option<f64>, /** What that comes to over a month. */ pub jump: f64, /** Too few days of this month are in to compare. */ pub early: bool }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Sums { pub now: f64, pub last: f64, /** The same days of last month. */ pub then: f64, /** The part of this month that's complete enough to compare. */ pub settled: f64, /** Where the month ends up if it goes on like the last week. */ pub pace: Option<f64>, pub upto: Date }
const MONTH: f64 = 30.4;
impl Costs {
    /// The currency most of it is in. Different currencies are never added up.
    pub fn currencies(&self) -> Vec<String> { let mut m: HashMap<&str, f64> = HashMap::new(); for r in &self.rows { *m.entry(&r.cur).or_default() += r.money.abs(); } let mut v: Vec<_> = m.into_iter().collect(); v.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(b.0))); v.into_iter().map(|x| x.0.to_string()).collect() }
    pub fn gaps(&self) -> impl Iterator<Item = &Read> { self.reads.iter().filter(|r| r.how.is_some()) }
    /// Subscriptions whose costs aren't all here.
    pub fn unread(&self) -> usize { let mut s: Vec<&str> = self.gaps().filter(|r| r.what != "Budgets").map(|r| r.sub.as_str()).collect(); s.sort(); s.dedup(); s.len() }
    /// Costs turn up a day or two late, so the last two days don't count for comparing.
    fn upto(&self) -> Date { self.today.checked_sub(2.days()).unwrap_or(self.today) }
    pub fn sums(&self, cur: &str) -> Sums {
        let (m, p, upto) = (first(self.today), before(self.today), self.upto()); let days = |a: Date, b: Date| self.days.iter().filter(|d| d.cur == cur && d.day >= a && d.day <= b).map(|d| d.money).sum::<f64>(); let months = |x: Date| self.rows.iter().filter(|r| r.cur == cur && r.month == x).map(|r| r.money).sum::<f64>();
        let whole = upto >= m; let same = p.checked_add((i64::from(upto.day()) - 1).days()).unwrap_or(p).min(p.last_of_month()); let week = upto.checked_sub(6.days()).unwrap_or(upto); let left = f64::from(self.today.days_in_month()) - if whole { f64::from(upto.day()) } else { 0. };
        Sums { now: months(m), last: months(p), then: if whole { days(p, same) } else { 0. }, settled: if whole { days(m, upto) } else { 0. }, pace: self.days.iter().any(|d| d.cur == cur && d.day >= week).then(|| if whole { days(m, upto) } else { 0. } + days(week, upto) / 7. * left), upto }
    }
    /// Money per day, oldest first, from the start of last month.
    pub fn daily(&self, cur: &str) -> Vec<(Date, f64)> { let mut m: BTreeMap<Date, f64> = BTreeMap::new(); let mut d = before(self.today); while d <= self.today { m.insert(d, 0.); let Ok(n) = d.tomorrow() else { break }; d = n; } for x in &self.days { if x.cur == cur && let Some(e) = m.get_mut(&x.day) { *e += x.money; } } m.into_iter().collect() }
    pub fn by(&self, by: &By, cur: &str, v: &Inventory) -> Vec<Slice> {
        let (m, p) = (first(self.today), before(self.today)); let tags: HashMap<&str, &Thing> = if let By::Tag(_) = by { v.things.iter().chain(&v.groups).map(|x| (x.id.as_str(), x)).collect() } else { HashMap::new() }; let mut o: HashMap<String, (String, f64, f64)> = HashMap::new();
        for r in self.rows.iter().filter(|r| r.cur == cur) {
            let part = |n: usize| r.id.trim_matches('/').split('/').nth(n).unwrap_or("").to_string(); let (key, name) = match by { By::Sub => (r.sub.clone(), v.sub_name(&r.sub)), By::Service => (r.service.clone(), r.service.clone()), By::Group => { let g = part(3); if g.is_empty() || part(2) != "resourcegroups" { (format!("{}/", r.sub), "Not in a resource group".into()) } else { (format!("/subscriptions/{}/resourcegroups/{g}", r.sub), g) } } By::Thing => if r.id.is_empty() { (String::new(), "Not tied to a resource".into()) } else { (r.id.clone(), r.id.rsplit('/').next().unwrap_or("").into()) }, By::Tag(k) => match owner(&r.id, &tags) { Some(x) => match x.tags.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)) { Some((_, w)) if !w.is_empty() => (format!("={w}"), w.clone()), _ => ("no".into(), format!("No {k} tag")) }, None => ("gone".into(), "Not in your inventory".into()) } };
            let e = o.entry(key).or_insert((name, 0., 0.)); if r.month == m { e.1 += r.money } else if r.month == p { e.2 += r.money }
        }
        // Today is only starting, so the speed is worked out up to yesterday.
        let (dn, dl) = (f64::from(self.today.day() - 1).max(1.), f64::from(p.days_in_month())); let mut s: Vec<Slice> = o.into_iter().map(|(key, (name, now, last))| { let (a, b) = (now / dn, last / dl); /* Azure runs a day or two behind, so the first days look like everything stopped. */ if self.today.day() < 4 { return Slice { key, name, now, last, change: None, jump: 0., early: true }; } Slice { key, name, now, last, change: (b > 0.0001).then(|| a / b - 1.), jump: (a - b) * MONTH, early: false } }).collect(); s.sort_by(|a, b| b.now.total_cmp(&a.now).then(b.last.total_cmp(&a.last)).then(a.key.cmp(&b.key))); s
    }
    /// What one thing is costing a month, by how it's gone lately. None if that isn't known.
    pub fn monthly(&self, id: &str, cur: &str) -> Option<f64> { let (m, p) = (first(self.today), before(self.today)); let sum = |x: Date| self.rows.iter().filter(|r| r.cur == cur && r.month == x && (r.id == id || r.id.strip_prefix(id).is_some_and(|r| r.starts_with('/')))).map(|r| r.money).sum::<f64>(); let (a, b) = (sum(m), sum(p)); if a == 0. && b == 0. { return None; } Some(if self.today.day() > 5 { a / f64::from(self.today.day() - 1) * MONTH } else { b / f64::from(p.days_in_month()) * MONTH }) }
}
/// The thing a charge belongs to, or the nearest thing above it.
fn owner<'a>(id: &str, m: &HashMap<&str, &'a Thing>) -> Option<&'a Thing> { let mut s = id; loop { if let Some(x) = m.get(s) { return Some(x); } s = s.rsplit_once('/')?.0; if !s.contains("/providers/") { return None; } } }

/// Something that seems to be paid for and not used.
#[derive(Debug, Clone, PartialEq)] pub struct Idle { pub id: String, pub name: String, pub what: &'static str, pub why: String, pub monthly: Option<f64> }
pub fn idle(v: &Inventory, cur: &str) -> Vec<Idle> {
    let none = |x: &Value| x.is_null() || x.as_array().is_some_and(Vec::is_empty); let today = if v.costs.at == 0 { today() } else { v.costs.today }; let mut o = vec![]; let links: std::collections::HashSet<String> = v.things.iter().filter(|x| x.kind == "microsoft.network/connections").flat_map(|x| ["virtualNetworkGateway1", "virtualNetworkGateway2"].map(|k| x.props[k]["id"].as_str().unwrap_or("").to_lowercase())).collect();
    for x in &v.things {
        let p = &x.props; let (what, why) = match x.kind.as_str() {
            "microsoft.compute/disks" if p["diskState"] == "Unattached" => ("Disk", "It isn't attached to anything.".to_string()),
            "microsoft.compute/virtualmachines" if p["extended"]["instanceView"]["powerState"]["code"] == "PowerState/stopped" => ("Virtual machine", "It was shut down from the inside, so Azure still charges for it. Stopping it in Azure frees it.".into()),
            "microsoft.network/publicipaddresses" if none(&p["ipConfiguration"]) && none(&p["natGateway"]) => ("Public IP address", "Nothing uses it.".into()),
            "microsoft.web/serverfarms" if p["numberOfSites"] == 0 => ("App service plan", "It has no apps on it.".into()),
            "microsoft.network/natgateways" if none(&p["subnets"]) => ("NAT gateway", "No subnet uses it.".into()),
            "microsoft.network/loadbalancers" if none(&p["backendAddressPools"]) => ("Load balancer", "It has nothing behind it.".into()),
            "microsoft.network/privateendpoints" if ["privateLinkServiceConnections", "manualPrivateLinkServiceConnections"].iter().flat_map(|k| p[k].as_array().into_iter().flatten()).any(|c| ["Disconnected", "Rejected"].contains(&c["properties"]["privateLinkServiceConnectionState"]["status"].as_str().unwrap_or(""))) => ("Private endpoint", "What it led to has cut it off.".into()),
            "microsoft.network/virtualnetworkgateways" if !links.contains(&x.id) && none(&p["vpnClientConfiguration"]["vpnClientAddressPool"]["addressPrefixes"]) && ["Vpn", "ExpressRoute"].iter().any(|k| p["gatewayType"] == *k) => ("Gateway", "No connection uses it, that you can see.".into()),
            "microsoft.network/applicationgateways" if p["backendAddressPools"].as_array().is_some_and(|l| l.iter().all(|b| none(&b["properties"]["backendAddresses"]) && none(&b["properties"]["backendIPConfigurations"]))) && none(&p["redirectConfigurations"]) => ("Application gateway", "It has nothing behind it.".into()),
            "microsoft.network/expressroutecircuits" if p["serviceProviderProvisioningState"] == "NotProvisioned" => ("ExpressRoute circuit", "The provider hasn't set it up. Azure charges for it from the day it's made.".into()),
            "microsoft.network/ddosprotectionplans" if none(&p["virtualNetworks"]) && none(&p["publicIPAddresses"]) => ("DDoS protection plan", "It protects nothing.".into()),
            "microsoft.compute/snapshots" => { let Some(d) = date(&p["timeCreated"]) else { continue }; let n = d.until(today).map_or(0, |s| s.get_days()); if n < 90 { continue; } ("Snapshot", format!("It was made {n} days ago.")) }
            _ => continue,
        };
        o.push(Idle { id: x.id.clone(), name: x.name.clone(), what, why, monthly: v.costs.monthly(&x.id, cur) });
    }
    o.sort_by(|a, b| b.monthly.unwrap_or(0.).total_cmp(&a.monthly.unwrap_or(0.)).then(a.name.cmp(&b.name))); o
}
/// 1234.5 CAD as CA$1,235. Small amounts keep their cents.
pub fn cash(n: f64, cur: &str) -> String {
    let sign = match cur { "USD" => "US$", "CAD" => "CA$", "AUD" => "A$", "NZD" => "NZ$", "EUR" => "€", "GBP" => "£", "JPY" => "¥", "INR" => "₹", "" => "", c => return format!("{}{} {c}", if n < 0. { "−" } else { "" }, digits(n.abs())) }; format!("{}{sign}{}", if n < 0. && digits(n.abs()) != "0.00" { "−" } else { "" }, digits(n.abs()))
}
fn digits(n: f64) -> String { if n < 99.995 { return format!("{n:.2}"); } let s = format!("{n:.0}"); let mut o = String::new(); for (i, c) in s.chars().enumerate() { if i > 0 && (s.len() - i).is_multiple_of(3) { o.push(','); } o.push(c); } o }

/// A cost answer is a table, with its columns named apart from its rows.
pub fn table(v: &Value) -> Option<Vec<BTreeMap<String, Value>>> { let cols: Vec<String> = v["properties"]["columns"].as_array()?.iter().map(|c| t(&c["name"]).to_lowercase()).collect(); v["properties"]["rows"].as_array()?.iter().map(|r| { let r = r.as_array()?; (r.len() == cols.len()).then(|| cols.iter().cloned().zip(r.iter().cloned()).collect()) }).collect() }
pub type Rows = Answer<BTreeMap<String, Value>>;

#[cfg(test)] mod tests {
    use super::*;
    fn d(s: &str) -> Date { s.parse().unwrap() }
    #[test] fn says_money() { assert_eq!(cash(1234.5, "CAD"), "CA$1,234"); assert_eq!(cash(1234567.8, "USD"), "US$1,234,568"); assert_eq!(cash(-3.456, "EUR"), "−€3.46"); assert_eq!(cash(99.999, "GBP"), "£100"); assert_eq!(cash(12., "SEK"), "12.00 SEK"); assert_eq!(cash(-0.001, "USD"), "US$0.00"); }
    #[test] fn dates() { assert_eq!(date(&json!(20261229)), Some(d("2026-12-29"))); assert_eq!(date(&json!("2026-12-01T00:00:00")), Some(d("2026-12-01"))); assert_eq!(date(&json!("soon")), None); }
    fn made(today: &str) -> Costs { let today = d(today); let (m, p) = (first(today), before(today)); let mut c = Costs { today, ..Default::default() }; let mut x = p; while x <= today { let v = if x >= m { 12. } else { 10. }; c.days.push(Day { sub: "s".into(), service: "S".into(), day: x, money: v, cur: "CAD".into() }); x = x.tomorrow().unwrap(); } for (a, k) in [(m, 12. * f64::from(today.day() - 1)), (p, 10. * f64::from(p.days_in_month()))] { c.rows.push(Cost { sub: "s".into(), id: "/subscriptions/s/resourcegroups/g/providers/a/b/c".into(), service: "S".into(), month: a, money: k, cur: "CAD".into() }); } c.rows.push(Cost { cur: "USD".into(), month: m, money: 5., ..Default::default() }); c }
    #[test] fn adds_up() {
        let b = made("2026-12-02").by(&By::Group, "CAD", &Inventory::default()); assert!(b.iter().all(|x| x.early && x.change.is_none() && x.jump == 0.)); let c = made("2026-12-29"); assert_eq!(c.currencies(), ["CAD", "USD"]); let s = c.sums("CAD"); assert_eq!((s.now, s.last, s.settled, s.then), (336., 300., 324., 270.)); assert!((s.pace.unwrap() - 372.).abs() < 0.01, "{s:?}"); let b = c.by(&By::Group, "CAD", &Inventory::default()); assert_eq!((b.len(), b[0].name.as_str()), (1, "g")); assert!((b[0].change.unwrap() - 0.2).abs() < 0.001 && (b[0].jump - 60.8).abs() < 0.01); assert!((c.monthly("/subscriptions/s/resourcegroups/g/providers/a/b/c", "CAD").unwrap() - 364.8).abs() < 0.01); assert_eq!(c.monthly("/subscriptions/s/resourcegroups/g/providers/a/b", "CAD").map(|x| x > 0.), Some(true)); assert_eq!(c.monthly("/subscriptions/s/resourcegroups/g/providers/a/b/cc", "CAD"), None);
        // On the first of the month there's nothing to compare yet, and nothing falls over.
        for t in ["2027-01-01", "2027-01-02", "2028-03-01", "2027-03-31"] { let c = made(t); let s = c.sums("CAD"); assert!(s.pace.unwrap() > 200., "{t} {s:?}"); if t.ends_with("01") || t.ends_with("02") { assert_eq!((s.settled, s.then), (0., 0.)); } c.by(&By::Sub, "CAD", &Inventory::default()); assert!(c.daily("CAD").len() > 28); }
    }
}
