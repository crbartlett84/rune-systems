//! What's new since last time, and what Microsoft says about the parts of Azure in use.
//!
//! Watch compares what's true now with what it has already mentioned. The first look at anything is a starting point,
//! not news, and something that can't be read for a day doesn't become news again when it can.
use crate::{answer::{Ledger, Read, Spot}, azure::Az, costs::cash, drift::Drift, inventory::{Inventory, Knowns, kind_word}, answer::How};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// Something Microsoft has said. One notice can touch many subscriptions.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Notice { pub id: String, pub kind: What, pub title: String, pub text: String, pub on: bool, pub from: Option<i64>, pub to: Option<i64>, pub updated: Option<i64>, pub subs: Vec<String>, /** Said to everyone on Azure's status page, not to these subscriptions. */ pub public: bool, /** The part of Microsoft 365 it's about. Empty when it's about Azure. */ pub service: String }
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)] pub enum What { Outage, Security, Retirement, Maintenance, Billing, #[default] Advice }
impl What {
    pub fn word(self) -> &'static str { match self { What::Outage => "Outage", What::Security => "Security notice", What::Retirement => "Retirement", What::Maintenance => "Planned maintenance", What::Billing => "Billing notice", What::Advice => "Health advisory" } }
    fn read(kind: &str, sub: &str) -> Option<Self> { Some(match (kind.to_lowercase().as_str(), sub.to_lowercase().as_str()) { (_, "retirement") => What::Retirement, ("serviceissue" | "emergingissues", _) => What::Outage, ("plannedmaintenance", _) => What::Maintenance, ("securityadvisory", _) => What::Security, ("billing", _) => What::Billing, ("rca" | "pir", _) => return None, _ => What::Advice }) }
}
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Health { pub at: i64, pub notices: Vec<Notice>, pub reads: Vec<Read> }
impl Health { pub fn gaps(&self) -> impl Iterator<Item = &Read> { self.reads.iter().filter(|r| r.how.is_some()) } pub fn now(&self) -> impl Iterator<Item = &Notice> { self.notices.iter().filter(|n| n.on) } /** The same, about Azure only. */ pub fn azure(&self) -> impl Iterator<Item = &Notice> { self.now().filter(|n| n.service.is_empty()) } /** And about Microsoft 365 only. */ pub fn office(&self) -> impl Iterator<Item = &Notice> { self.now().filter(|n| !n.service.is_empty()) }
    /// Where something couldn't be read this time, what was read last time stays, with the gap beside it.
    pub fn after(mut self, was: &Health) -> Self { let bad: Vec<String> = self.gaps().map(|r| r.id.clone()).collect(); for n in &was.notices { let from = if !n.service.is_empty() { "office" } else if n.public { "status" } else { "health" }; if bad.iter().any(|b| b == from) && !self.notices.iter().any(|x| x.id == n.id) { self.notices.push(n.clone()); } } if !bad.is_empty() && bad.len() == self.reads.len() && was.at != 0 { self.at = was.at; } self.sort(); self }
    fn sort(&mut self) { self.notices.sort_by_key(|n| (!n.on, n.kind, std::cmp::Reverse(n.updated.or(n.from)))); self.notices.truncate(800); }
}

/// Azure gives these as dates, as milliseconds, or as counts of a ten-millionth of a second since the year 1.
pub(crate) fn when(v: &Value) -> Option<i64> { let n = match v { Value::String(s) => match s.parse::<jiff::Timestamp>() { Ok(t) => return Some(t.as_second()).filter(|t| *t > 0), Err(_) => s.parse::<i64>().ok()? }, v => v.as_i64()? }; let s = if n > 100_000_000_000_000_000 { n / 10_000_000 - 62_135_596_800 } else if n > 100_000_000_000 { n / 1000 } else { n }; (s > 0 && s < 32_503_680_000).then_some(s) }
pub(crate) fn field<'a>(p: &'a Value, k: &str) -> &'a Value { p.as_object().and_then(|o| o.iter().find(|(n, _)| n.eq_ignore_ascii_case(k))).map_or(&Value::Null, |x| x.1) }
/// Words out of a bit of HTML.
pub(crate) fn words(s: &str) -> String {
    let mut o = String::new(); let mut inside = false; for c in s.chars() { match c { '<' => { inside = true; o.push(' '); } '>' if inside => inside = false, c if !inside => o.push(c), _ => {} } }
    for (a, b) in [("&nbsp;", " "), ("&lt;", "<"), ("&gt;", ">"), ("&quot;", "\""), ("&#39;", "'"), ("&rsquo;", "'"), ("&ndash;", "-"), ("&amp;", "&")] { o = o.replace(a, b); } o.split_whitespace().collect::<Vec<_>>().join(" ").replace(" .", ".").replace(" ,", ",")
}
fn part(s: &str, tag: &str) -> String { let (a, b) = (format!("<{tag}>"), format!("</{tag}>")); let t = s.split_once(&a).and_then(|x| x.1.split_once(&b)).map_or("", |x| x.0).trim(); let t = t.strip_prefix("<![CDATA[").and_then(|t| t.strip_suffix("]]>")).unwrap_or(t); if t.contains("&lt;") { words(&t.replace("&lt;", "<").replace("&gt;", ">")) } else { words(t) } }
const HEALTH: &str = "servicehealthresources | where type =~ 'microsoft.resourcehealth/events' | project id, name, subscriptionId, properties | order by id asc";
/// Asks Azure about these subscriptions, its public status page about everyone, and Microsoft 365 if there's a way in.
pub fn gather(z: &Az, office: Option<&Az>) -> Health {
    let mut l = Ledger::default(); let now = jiff::Timestamp::now().as_second(); let mut m: BTreeMap<String, Notice> = BTreeMap::new();
    for r in l.open(Spot::new("Microsoft's notices", "Azure Service Health", "health").fix("The Reader role on your subscriptions."), z.search(HEALTH)) {
        let p = &r["properties"]; let f = |k: &str| field(p, k).as_str().unwrap_or("").to_string(); let id = Some(f("TrackingId")).filter(|i| !i.is_empty()).unwrap_or_else(|| r["name"].as_str().unwrap_or("").into()); let Some(kind) = What::read(&f("EventType"), &f("EventSubType")) else { continue }; if id.is_empty() { continue; } let to = when(field(p, "ImpactMitigationTime")); let on = f("Status").eq_ignore_ascii_case("active") && !(kind == What::Maintenance && to.is_some_and(|t| t < now));
        let n = m.entry(id.clone()).or_insert_with(|| Notice { id, kind, title: words(&f("Title")), text: words(&Some(f("Summary")).filter(|s| !s.is_empty()).unwrap_or_else(|| f("Description"))), on, from: when(field(p, "ImpactStartTime")), to, updated: when(field(p, "LastUpdateTime")), ..Default::default() }); n.on |= on; let s = r["subscriptionId"].as_str().unwrap_or("").to_lowercase(); if !s.is_empty() && !n.subs.contains(&s) { n.subs.push(s); }
    }
    for n in l.open(Spot::new("Microsoft's notices", "Azure's status page", "status"), z.status().map(Some)) { m.entry(n.id.clone()).or_insert(n); }
    let mut h = Health { at: now, notices: m.into_values().collect(), reads: l.close() }; if let Some(z) = office { let (n, r) = crate::office::notices(z, now); h.notices.extend(n); h.reads.extend(r); } h.sort(); h
}
/// Azure's status feed. It's empty when all is well.
pub fn feed(s: &str) -> Option<Vec<Notice>> { if !s.contains("<rss") || !s.contains("</rss>") { return None; } Some(s.split("<item>").skip(1).map(|i| { let i = i.split("</item>").next().unwrap_or(""); let title = part(i, "title"); let id = Some(part(i, "guid")).filter(|g| !g.is_empty()).unwrap_or_else(|| title.clone()); let at = jiff::fmt::rfc2822::parse(part(i, "pubDate").trim_end_matches(" Z")).ok().map(|z| z.timestamp().as_second()).or_else(|| part(i, "pubDate").parse::<jiff::Timestamp>().ok().map(|t| t.as_second())); Notice { id: format!("public-{id}"), kind: What::Outage, title, text: part(i, "description"), on: true, from: at, updated: at, public: true, ..Default::default() } }).filter(|n| !n.title.is_empty()).collect()) }

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)] pub enum Kind { Ending, Hand, Open, Gap, Cost, Microsoft, Backup, Defender, Office }
impl Kind {
    pub const ALL: [Kind; 9] = [Kind::Ending, Kind::Hand, Kind::Defender, Kind::Open, Kind::Backup, Kind::Gap, Kind::Cost, Kind::Microsoft, Kind::Office];
    pub fn name(self) -> &'static str { match self { Kind::Ending => "Things about to end", Kind::Hand => "Changes by hand", Kind::Open => "Open to the internet", Kind::Gap => "New blind spots", Kind::Cost => "Costs", Kind::Microsoft => "Microsoft's notices", Kind::Office => "Microsoft 365 incidents", Kind::Backup => "Backups", Kind::Defender => "Defender alerts" } }
    pub fn about(self) -> &'static str { match self { Kind::Defender => "Something that looks like an attack, or a way in that Defender has traced.", Kind::Ending => "Secrets, certificates and app sign-ins, 30, 14 and 3 days before, and when they end.", Kind::Hand => "Something Terraform looks after was changed or deleted by a person. Needs a repo or state on the Repos page.", Kind::Open => "A port opened to anyone, or a database, vault or storage account made public.", Kind::Gap => "Somewhere RuneCloud isn't let in, that you haven't said you know about.", Kind::Cost => "A budget at 90% or over, a month heading well above the last, or a service that cost far more in a day than it usually does.", Kind::Office => "An incident in a Microsoft 365 service you use, and when it's over. Advisories are only listed. Needs a sign-in, under Microsoft 365 on this page.", Kind::Microsoft => "Outages, maintenance, retirements and security notices for your subscriptions, and big outages for everyone.", Kind::Backup => "A machine's backups failed, stopped, or fell more than a week behind, or a new machine has none that RuneCloud can see." } }
}
/// How someone wants it to work.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Wish { pub on: bool, pub hours: i64, /** These are listed, without a notification. */ pub quiet: Vec<Kind>, /** Has been told it stays by the clock. */ pub hid: bool, /** What counts as a jump in cost. */ pub jump: crate::spike::Want }
impl Default for Wish { fn default() -> Self { Self { on: false, hours: 4, quiet: vec![], hid: false, jump: Default::default() } } }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct Event { pub key: String, pub kind: Kind, pub title: String, pub text: String, pub at: i64, /** An ID in the inventory to open, if there is one. */ pub id: String, pub seen: bool, /** True already when Watch began. */ pub old: bool }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Log { pub tenant: String, /** The last check that worked. */ pub last: i64, pub tried: i64, pub fails: u32, pub trouble: Option<String>, begun: BTreeSet<Kind>, /** What's been mentioned, and when it was last true. */ told: BTreeMap<String, i64>, pub events: Vec<Event> }

/// Everything worth a mention that's true now. The key says what makes it the same news.
fn true_now(v: &Inventory, d: &Drift, known: &Knowns, jump: crate::spike::Want, now: i64) -> Vec<Event> {
    let mut o: Vec<Event> = vec![]; let mut add = |kind: Kind, key: String, title: String, text: String, id: &str| o.push(Event { key: format!("{kind:?}|{key}"), kind, title, text, at: now, id: id.into(), seen: false, old: false }); let last = |id: &str| id.rsplit('/').next().unwrap_or("").to_string();
    for e in v.ends.iter().filter(|e| !e.off) { let Some(at) = e.at else { continue }; let left = (at - now).div_euclid(86_400); let step = if left < -30 { continue } else if at <= now { 0 } else if left < 3 { 3 } else if left < 14 { 14 } else if left < 30 { 30 } else { continue }; add(Kind::Ending, format!("{}|{}|{}|{}|{step}", e.what, e.name, e.on, at.div_euclid(86_400)), format!("{} {}", e.name, if step == 0 { "has ended".into() } else if left == 0 { "ends within a day".into() } else if left == 1 { "ends tomorrow".into() } else { format!("ends in {left} days") }), if e.what.starts_with("App ") { e.what.clone() } else { format!("{} in {}", e.what, e.on) }, ""); }
    for h in &d.hand { let p: Vec<&str> = h.props.iter().take(3).map(|p| p.0.trim_start_matches("properties.")).collect(); add(Kind::Hand, format!("{}|{}", h.id, h.at), format!("{} was changed by hand", h.name), format!("By {}. {}{}The next apply may undo it.", h.who, if p.is_empty() { String::new() } else { format!("Changed: {}", p.join(", ")) }, if p.is_empty() { "" } else if h.props.len() > 3 { " and more. " } else { ". " }), &h.id); }
    for g in &d.gone { add(Kind::Hand, format!("gone|{}", g.id), format!("{} was deleted from Azure", last(&g.id)), format!("Terraform still has it.{}", g.who.as_ref().map_or(String::new(), |(w, _)| format!(" Deleted by {w}."))), ""); }
    for (id, key, title, text) in exposed(v) { add(Kind::Open, key, title, text, &id); }
    for r in v.safety.raw.iter().filter(|r| r.from == crate::safety::From::Alert && r.bad > crate::safety::Bad::Low || r.from == crate::safety::From::Path) { add(Kind::Defender, r.id.clone(), format!("{}: {}", r.from.word(), r.title), format!("On {}. {}", last(&r.on), r.why.chars().take(160).collect::<String>()), &r.on); }
    // One that broke rather than being refused is usually a bad moment, and the page says so without a fuss.
    for b in v.blind() { let r = b[0]; if !matches!(r.how, Some(How::Denied | How::Hidden | How::Blocked)) || !b.iter().any(|r| Inventory::open_gap(r, known)) { continue; } add(Kind::Gap, format!("{}|{:?}", r.id, r.how), format!("New blind spot: {}", if r.id.starts_with("/subscriptions/") && r.name.len() == 36 { "a subscription" } else { &r.name }), format!("{}: {}", b.iter().map(|x| x.what.as_str()).collect::<Vec<_>>().join(", "), r.why), ""); }
    // Backups that couldn't be read aren't news about the machines.
    if !v.reads.iter().any(|r| r.what == "Backups" && r.how.is_some()) { for b in crate::moves::backups(v, now) { use crate::moves::State::*; if !b.kind.ends_with("virtualmachines") || matches!(b.state, Good | Waiting) { continue; } add(Kind::Backup, format!("{}|{:?}", b.id, b.state), match b.state { None => format!("{} has no backup", b.name), Stopped => format!("{}'s backups were stopped", b.name), _ => format!("{}'s backups are in trouble", b.name) }, format!("{} In {}.", b.why, b.group), &b.id); } }
    let c = &v.costs; let month = format!("{}-{}", c.today.year(), c.today.month()); for b in &c.budgets { if b.limit <= 0. { continue; } let part = b.spent / b.limit; let step = if part >= 1. { 100 } else if part >= 0.9 { 90 } else { continue }; add(Kind::Cost, format!("budget|{}|{}|{month}|{step}", b.sub, b.name), if step == 100 { format!("The budget {} is used up", b.name) } else { format!("The budget {} is at {:.0}%", b.name, part * 100.) }, format!("{} of {} spent, in {}.", cash(b.spent, &b.cur), cash(b.limit, &b.cur), v.sub_name(&b.sub)), ""); }
    let jumps = crate::spike::look(c, jump); for s in &jumps { let why = crate::spike::behind(v, s); add(Kind::Cost, format!("jump|{}", s.key()), s.title(v), format!("{}{}", s.text(), why.first().map_or(String::new(), |w| format!(" {}.", w.1))), why.first().map_or("", |w| &w.0)); }
    for cur in c.currencies() { let s = c.sums(&cur); if let Some(p) = s.pace && c.today.day() > 5 && s.last > 0. && p > s.last * 1.25 && p - s.last > 100. { add(Kind::Cost, format!("month|{cur}|{month}"), format!("This month is heading for {}", cash(p, &cur)), format!("Last month was {}.", cash(s.last, &cur)), ""); }
        // The last two days are still being counted.
        let days: Vec<_> = c.daily(&cur).into_iter().filter(|x| x.0 <= s.upto).collect(); if days.len() > 8 { let (d, m) = days[days.len() - 1]; let w = &days[days.len() - 8..days.len() - 1]; let usual = w.iter().map(|x| x.1).sum::<f64>() / 7.; if usual > 0. && m > usual * 1.6 && m - usual > 50. && !jumps.iter().any(|j| j.cur == cur && j.from <= d && (j.on || j.from == d)) { add(Kind::Cost, format!("day|{cur}|{d}"), format!("{} cost {}", d.strftime("%-d %B"), cash(m, &cur)), format!("The week before averaged {} a day.", cash(usual, &cur)), ""); } } }
    for n in v.health.office().filter(|n| n.kind == What::Outage) { add(Kind::Office, n.id.clone(), format!("{}: {}", n.service, n.title), n.text.lines().next().unwrap_or("").chars().take(200).collect(), ""); }
    for n in v.health.azure() { let on: Vec<String> = n.subs.iter().take(3).map(|s| v.sub_name(s)).collect(); let whom = if n.public { "For everyone on Azure.".to_string() } else if on.is_empty() { String::new() } else { format!("Affects {}{}.", on.join(", "), if n.subs.len() > 3 { format!(" and {} more", n.subs.len() - 3) } else { String::new() }) }; add(Kind::Microsoft, n.id.clone(), format!("{}: {}", n.kind.word(), n.title), whom, ""); }
    o
}
/// What the internet can reach, as far as the settings say. The ID, a key, and what to say.
pub fn exposed(v: &Inventory) -> Vec<(String, String, String, String)> {
    let mut o = vec![]; let s = |v: &Value| v.as_str().unwrap_or("").to_string(); let is = |v: &Value, w: &str| v.as_str().is_some_and(|x| x.eq_ignore_ascii_case(w)); let many = |p: &Value, one: &str, all: &str| -> Vec<String> { p[all].as_array().into_iter().flatten().chain([&p[one]]).map(s).filter(|x| !x.is_empty()).collect() };
    for x in &v.things { let p = &x.props; let mut say = |k: &str, t: String, m: String| o.push((x.id.clone(), format!("{}|{k}", x.id), t, m)); let place = format!("{} in {}.", kind_word(&x.kind), x.group); match x.kind.as_str() {
        "microsoft.network/networksecuritygroups" => for r in p["securityRules"].as_array().into_iter().flatten() { let q = &r["properties"]; if !is(&q["direction"], "inbound") || !is(&q["access"], "allow") { continue; } if !many(q, "sourceAddressPrefix", "sourceAddressPrefixes").iter().any(|f| ["*", "internet", "any", "0.0.0.0/0", "0.0.0.0"].contains(&f.to_lowercase().as_str())) { continue; } let ports: Vec<String> = many(q, "destinationPortRange", "destinationPortRanges").into_iter().filter(|p| p != "443" && p != "80").collect(); if ports.is_empty() { continue; } let w = if ports.iter().any(|p| p == "*") { "every port".to_string() } else { format!("port {}", ports.join(", ")) }; say(&format!("{}|{w}", s(&r["name"])), format!("{} lets anyone in on {w}", x.name), format!("The rule \"{}\". {place}", s(&r["name"]))); },
        "microsoft.sql/servers" | "microsoft.documentdb/databaseaccounts" | "microsoft.cache/redis" => if is(&p["publicNetworkAccess"], "enabled") { say("public", format!("{} takes connections from the internet", x.name), format!("Its firewall rules still apply. {place}")); },
        "microsoft.dbforpostgresql/flexibleservers" | "microsoft.dbformysql/flexibleservers" => if is(&p["network"]["publicNetworkAccess"], "enabled") { say("public", format!("{} takes connections from the internet", x.name), format!("Its firewall rules still apply. {place}")); },
        "microsoft.keyvault/vaults" => if is(&p["publicNetworkAccess"], "enabled") && !is(&p["networkAcls"]["defaultAction"], "deny") { say("public", format!("{} answers to any network", x.name), format!("People still need permission. {place}")); },
        "microsoft.storage/storageaccounts" => if p["allowBlobPublicAccess"] == true { say("blobs", format!("{} allows public files", x.name), format!("Anyone could read a container that's set to public. {place}")); },
        _ => {} } }
    o
}
impl Log {
    /// Notes what's new. What comes back is worth a notification.
    pub fn check(&mut self, v: &Inventory, d: &Drift, known: &Knowns, quiet: &[Kind], now: i64) -> Vec<Event> { self.check_for(v, d, known, quiet, Default::default(), now) }
    /// The same, with someone's own idea of what a jump in cost is.
    pub fn check_for(&mut self, v: &Inventory, d: &Drift, known: &Knowns, quiet: &[Kind], jump: crate::spike::Want, now: i64) -> Vec<Event> {
        if self.tenant != v.tenant { *self = Log { tenant: v.tenant.clone(), last: self.last, tried: self.tried, ..Default::default() }; } let all = true_now(v, d, known, jump, now); let mut news = vec![];
        let ready = |k: Kind| match k { Kind::Cost => v.costs.at != 0, Kind::Defender => v.safety.at != 0 && v.safety.reads.iter().any(|r| r.what == "Security alerts" && r.how.is_none()), Kind::Backup => v.reads.iter().any(|r| r.what == "Backups" && r.how.is_none()), Kind::Hand => v.at != 0 && !v.code.states.is_empty(), Kind::Microsoft => v.health.at != 0 && v.health.reads.iter().any(|r| r.what != crate::office::PLACE && r.how.is_none()), Kind::Office => v.health.reads.iter().any(|r| r.id == "office" && r.how.is_none()), _ => v.at != 0 };
        for mut e in all { let first = !self.begun.contains(&e.kind); if self.told.insert(e.key.clone(), now).is_some() { continue; } e.old = first; e.seen = first; if !first && !quiet.contains(&e.kind) { news.push(e.clone()); } self.events.insert(0, e); }
        for k in Kind::ALL { if ready(k) { self.begun.insert(k); } }
        // Something Microsoft had open and has now closed is news too.
        for n in v.health.notices.iter().filter(|n| !n.on && n.kind == What::Outage) { let kind = if n.service.is_empty() { Kind::Microsoft } else { Kind::Office }; if self.told.contains_key(&format!("{kind:?}|{}", n.id)) && self.told.insert(format!("{kind:?}|{}|over", n.id), now).is_none() { let e = Event { key: format!("{kind:?}|{}|over", n.id), kind, title: format!("Over: {}", n.title), text: "Microsoft says this is fixed.".into(), at: now, id: String::new(), seen: false, old: false }; if !quiet.contains(&kind) { news.push(e.clone()); } self.events.insert(0, e); } }
        self.told.retain(|_, t| now - *t < 45 * 86_400); self.events.retain(|e| now - e.at < 90 * 86_400); self.events.truncate(1000); news
    }
    pub fn new(&self) -> usize { self.events.iter().filter(|e| !e.seen).count() }
    pub fn worked(&mut self, now: i64) { self.last = now; self.tried = now; self.fails = 0; self.trouble = None; }
    /// Didn't work. True when it's time to say so: straight away for a sign-in, the second time for anything else, and once.
    pub fn stumbled(&mut self, why: &str, now: i64) -> bool { self.tried = now; let sign = |w: &str| w.contains("sign-in") || w.contains("signed in"); let before = self.fails >= 2 || self.trouble.as_deref().is_some_and(sign); self.fails += 1; self.trouble = Some(why.into()); !before && (self.fails >= 2 || sign(why)) }
    /// Whether it's time to look again.
    pub fn due(&self, hours: i64, now: i64) -> bool { now - self.last >= hours * 3600 && (self.trouble.is_none() || now - self.tried >= 900) }
}

#[cfg(test)] mod tests {
    use super::*; use crate::inventory::{Ends, Thing}; use serde_json::json;
    fn at(days: i64) -> i64 { 1_800_000_000 + days * 86_400 }
    #[test] fn tells_each_thing_once() {
        let mut v = Inventory { at: at(0), tenant: "t".into(), ..Default::default() }; let end = |n: &str, d: i64| Ends { what: "Secret".into(), name: n.into(), on: "kv".into(), at: Some(at(d)), ..Default::default() }; v.ends = vec![end("old", 5), end("later", 40)]; let (d, k) = (Drift::default(), Knowns::default()); let mut l = Log::default();
        assert!(l.check(&v, &d, &k, &[], at(0)).is_empty()); assert_eq!((l.events.len(), l.new()), (1, 0)); assert!(l.events[0].old);
        let n = l.check(&v, &d, &k, &[], at(11)); assert_eq!(n.iter().map(|e| e.title.as_str()).collect::<Vec<_>>(), ["old has ended", "later ends in 29 days"]); assert!(l.check(&v, &d, &k, &[], at(12)).is_empty()); assert_eq!(l.check(&v, &d, &k, &[], at(27))[0].title, "later ends in 13 days"); assert_eq!(l.check(&v, &d, &k, &[], at(38))[0].title, "later ends in 2 days"); assert_eq!(l.new(), 4);
        // Not readable for a while, then back: not news. Muted: listed, and quiet.
        let e = std::mem::take(&mut v.ends); assert!(l.check(&v, &d, &k, &[], at(38)).is_empty()); v.ends = e; assert!(l.check(&v, &d, &k, &[], at(39)).is_empty()); v.ends.push(end("new", 41)); assert!(l.check(&v, &d, &k, &[Kind::Ending], at(39)).is_empty()); assert_eq!(l.new(), 5);
        v.tenant = "other".into(); assert!(l.check(&v, &d, &k, &[], at(39)).is_empty()); assert_eq!(l.new(), 0);
    }
    #[test] fn a_port_opened() {
        let mut v = Inventory { at: at(0), ..Default::default() }; let r = |n: &str, from: &str, port: &str| json!({ "name": n, "properties": { "direction": "Inbound", "access": "Allow", "sourceAddressPrefix": from, "destinationPortRange": port } }); let nsg = |r: Value| Thing { id: "/x/nsg".into(), name: "nsg".into(), kind: "microsoft.network/networksecuritygroups".into(), props: json!({ "securityRules": r }), ..Default::default() }; v.things = vec![nsg(json!([r("web", "Internet", "443"), r("in", "10.0.0.0/8", "3389")]))]; let (d, k) = (Drift::default(), Knowns::default()); let mut l = Log::default(); l.check(&v, &d, &k, &[], at(0)); assert!(l.events.is_empty());
        v.things = vec![nsg(json!([r("web", "Internet", "443"), r("tmp", "*", "3389")]))]; let n = l.check(&v, &d, &k, &[], at(0)); assert_eq!(n[0].title, "nsg lets anyone in on port 3389"); assert_eq!(n[0].id, "/x/nsg");
    }
    #[test] fn says_when_it_cannot_look() { let mut l = Log::default(); assert!(!l.stumbled("offline", 1000)); assert!(l.stumbled("offline", 2000)); assert!(!l.stumbled("offline", 3000)); assert!(!l.due(1, 3600)); assert!(l.due(1, 4000)); l.worked(5000); assert!(!l.due(1, 6000) && l.due(1, 8600)); assert!(l.stumbled("No sign-in for this: AADSTS700082", 9000)); assert!(!l.stumbled("No sign-in for this", 9900)); }
    #[test] fn reads_dates_and_feeds() {
        assert_eq!(when(&json!("2026-12-29T17:20:00Z")), Some(1_798_564_800)); assert_eq!(when(&json!(1_798_564_800_000i64)), Some(1_798_564_800)); assert_eq!(when(&json!("639028180000000000")), Some(1_767_221_200)); assert_eq!(when(&json!("0001-01-01T00:00:00Z")), None);
        assert_eq!(feed("<rss><channel><title>Azure Status</title></channel></rss>"), Some(vec![])); assert_eq!(feed("<html>"), None); let f = feed("<rss><channel><item><title>Storage &amp; more - East US</title><guid>g1</guid><description>&lt;p&gt;We&#39;re &lt;b&gt;looking&lt;/b&gt; into it&lt;/p&gt;</description><pubDate>Tue, 29 Dec 2026 17:20:00 GMT</pubDate></item></channel></rss>").unwrap(); assert_eq!((f[0].title.as_str(), f[0].text.as_str(), f[0].public), ("Storage & more - East US", "We're looking into it", true)); assert_eq!(f[0].from, Some(1_798_564_800));
    }
}
