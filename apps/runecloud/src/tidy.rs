//! Clean-up: asks the owner of something unused what should happen to it, and keeps the answer. It never removes anything.
use crate::{costs::{self, Idle, cash}, drift, inventory::{Inventory, Thing, mentions, top}, owners::{Owners, Said as Names}};
use jiff::{ToSpan, civil::Date};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)] pub enum Said { Keep, Go }
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] pub struct Word { pub said: Said, pub at: i64, pub note: String, /** Ask again after this. */ pub until: Option<Date> }
/// What was asked about one thing. It's kept after the thing is gone.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Ask { pub tenant: String, pub id: String, pub name: String, pub what: String, pub why: String, pub place: String, /** Who was asked last. */ pub owner: String, pub first: i64, pub last: i64, pub times: u32, pub monthly: Option<f64>, pub cur: String, pub word: Option<Word>, /** People who said it isn't theirs. */ pub not: Vec<String> }

/// How long to wait before a reminder makes sense, in days.
pub const WAIT: i64 = 14;
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub enum Stage { Late, Back, New, Go, Waiting, Keep, Used, Unseen, Gone }
impl Stage {
    pub const ALL: [Stage; 9] = [Stage::Late, Stage::Back, Stage::New, Stage::Go, Stage::Waiting, Stage::Keep, Stage::Used, Stage::Unseen, Stage::Gone];
    pub fn word(self) -> &'static str { match self { Stage::Late => "No answer yet", Stage::Back => "Time to ask again", Stage::New => "Still to ask about", Stage::Go => "Can go", Stage::Waiting => "Waiting for an answer", Stage::Keep => "Kept on purpose", Stage::Used => "Doesn't look unused any more", Stage::Unseen => "Can't be seen any more", Stage::Gone => "Gone" } }
    pub fn about(self) -> &'static str { match self { Stage::Late => "Asked two weeks ago or more.", Stage::Back => "The owner wanted these for a while, and that time is up.", Stage::New => "Write to the owner first. Azure can't tell why something is kept.", Stage::Go => "The owner said so. RuneCloud doesn't remove them.", Stage::Waiting => "Asked in the last two weeks.", Stage::Keep => "They're not counted as waste until the date given.", Stage::Used => "Something uses them now, or they've changed.", Stage::Unseen => "They may be gone, or you may have lost access.", Stage::Gone => "Not in Azure any more, since you asked." } }
    /// Someone can be written to about it now.
    pub fn askable(self) -> bool { matches!(self, Stage::Late | Stage::Back | Stage::New) }
}
#[derive(Debug, Clone, PartialEq)] pub struct Row { pub id: String, pub name: String, pub what: String, pub why: String, pub place: String, pub owner: Option<String>, pub from: String, pub monthly: Option<f64>, /** It costs nothing, and is only in the way. */ pub free: bool, pub stage: Stage, pub ask: Option<Ask> }

/// Things with nothing using them that Azure doesn't charge for.
pub fn clutter(v: &Inventory) -> Vec<Idle> {
    let none = |x: &Value| x.is_null() || x.as_array().is_some_and(Vec::is_empty); let mut o = vec![]; const KINDS: [&str; 4] = ["microsoft.network/networkinterfaces", "microsoft.network/networksecuritygroups", "microsoft.network/routetables", "microsoft.compute/availabilitysets"];
    // Something else naming it counts as use, whatever its own record says.
    let mut named: BTreeSet<String> = BTreeSet::new(); for x in &v.things { mentions(&x.props, &mut |s| { let l = s.to_lowercase(); if KINDS.iter().any(|k| l.contains(k)) && !l.starts_with(&x.id) && let Some((.., Some(t))) = top(&l) { named.insert(t); } }); }
    for x in &v.things {
        if !x.by.is_empty() || named.contains(&x.id) { continue; } let p = &x.props; let (what, why) = match x.kind.as_str() {
            "microsoft.network/networkinterfaces" if none(&p["virtualMachine"]) && none(&p["privateEndpoint"]) && none(&p["privateLinkService"]) => ("Network interface", "No machine uses it."),
            "microsoft.network/networksecuritygroups" if none(&p["subnets"]) && none(&p["networkInterfaces"]) => ("Network security group", "It isn't on a subnet or a network interface."),
            "microsoft.network/routetables" if none(&p["subnets"]) => ("Route table", "No subnet uses it."),
            "microsoft.compute/availabilitysets" if none(&p["virtualMachines"]) => ("Availability set", "It has no machines in it."),
            _ => continue,
        };
        o.push(Idle { id: x.id.clone(), name: x.name.clone(), what, why: why.into(), monthly: None });
    }
    // Only where the subscription answered. A group that looks empty may just be out of sight.
    let used: BTreeSet<String> = v.things.iter().filter_map(|x| top(&x.id)?.1).collect(); for g in &v.groups { if g.by.is_empty() && !used.contains(&g.id) && read(v, &g.sub) { o.push(Idle { id: g.id.clone(), name: g.name.clone(), what: "Resource group", why: "Azure's search lists nothing in it.".into(), monthly: None }); } }
    o.sort_by(|a, b| a.what.cmp(b.what).then(a.name.cmp(&b.name))); o
}
/// Whether what's in a subscription was really read.
fn read(v: &Inventory, sub: &str) -> bool { v.things.iter().any(|x| x.sub == sub) && !v.reads.iter().any(|r| r.what == "Resources" && r.how.is_some() && (r.sub.is_empty() || r.sub == sub)) }
fn place(v: &Inventory, x: &Thing) -> String { if x.kind.ends_with("/resourcegroups") || x.group.is_empty() { v.sub_name(&x.sub).to_string() } else { format!("{}, {}", x.group, v.sub_name(&x.sub)) } }

pub fn rows(v: &Inventory, asks: &[Ask], names: &Names, cur: &str, now: i64, today: Date) -> Vec<Row> {
    let own = Owners::new(v, names); let things: HashMap<&str, &Thing> = v.things.iter().chain(&v.groups).map(|x| (x.id.as_str(), x)).collect(); let kept: HashMap<&str, &Ask> = asks.iter().filter(|a| a.tenant == v.tenant).map(|a| (a.id.as_str(), a)).collect(); let mut o = vec![]; let mut done = BTreeSet::new();
    for (free, i) in costs::idle(v, cur).into_iter().map(|i| (false, i)).chain(clutter(v).into_iter().map(|i| (true, i))) {
        let Some(x) = things.get(i.id.as_str()) else { continue }; let a = kept.get(i.id.as_str()).copied(); done.insert(i.id.clone());
        // Someone who said it isn't theirs isn't asked again because of an old tag.
        let who = own.of(x).filter(|w| !a.is_some_and(|a| a.not.iter().any(|n| n.eq_ignore_ascii_case(w.0))));
        let stage = match a { None => Stage::New, Some(a) => match &a.word { Some(w) if w.said == Said::Go => Stage::Go, Some(w) if w.until.is_none_or(|d| d > today) => Stage::Keep, Some(_) => Stage::Back, None if a.times == 0 => Stage::New, None if now - a.last >= WAIT * 86_400 => Stage::Late, None => Stage::Waiting } };
        o.push(Row { place: place(v, x), owner: who.map(|w| w.0.to_string()), from: who.map_or(String::new(), |w| w.1.word().into()), id: i.id, name: i.name, what: i.what.into(), why: i.why, monthly: i.monthly, free, stage, ask: a.cloned() });
    }
    for a in kept.values().filter(|a| !done.contains(&a.id) && (a.times > 0 || a.word.is_some())) {
        let stage = if things.contains_key(a.id.as_str()) { Stage::Used } else { let (sub, group) = top(&a.id).map_or((String::new(), None), |t| (t.0, t.1)); let told = v.changes.iter().any(|c| c.kind.eq_ignore_ascii_case("delete") && c.target.eq_ignore_ascii_case(&a.id)); if told || read(v, &sub) && group.is_some_and(|g| g != a.id && v.groups.iter().any(|x| x.id == g)) { Stage::Gone } else { Stage::Unseen } };
        o.push(Row { id: a.id.clone(), name: a.name.clone(), what: a.what.clone(), why: a.why.clone(), place: a.place.clone(), owner: Some(a.owner.clone()).filter(|w| !w.is_empty()), from: String::new(), monthly: a.monthly, free: a.monthly.is_none(), stage, ask: Some((*a).clone()) });
    }
    o.sort_by(|a, b| a.stage.cmp(&b.stage).then(a.free.cmp(&b.free)).then(b.monthly.unwrap_or(0.).total_cmp(&a.monthly.unwrap_or(0.))).then(a.name.cmp(&b.name)).then(a.id.cmp(&b.id))); o
}
/// What each owner can be asked now, the ones with most to save first. An empty name is nobody.
pub fn letters(r: &[Row]) -> Vec<(String, Vec<&Row>)> { let mut m: BTreeMap<String, (String, Vec<&Row>)> = BTreeMap::new(); for x in r.iter().filter(|x| x.stage.askable()) { let w = x.owner.clone().unwrap_or_default(); m.entry(w.to_lowercase()).or_insert_with(|| (w, vec![])).1.push(x); } let mut o: Vec<_> = m.into_values().collect(); let sum = |r: &[&Row]| r.iter().filter_map(|x| x.monthly).sum::<f64>(); o.sort_by(|a, b| a.0.is_empty().cmp(&b.0.is_empty()).then(sum(&b.1).total_cmp(&sum(&a.1))).then(a.0.cmp(&b.0))); o }

fn day(d: Date) -> String { d.strftime("%A %-d %B").to_string() }
/// The subject and the message to an owner, from the person who's asking.
pub fn letter(r: &[&Row], cur: &str, today: Date) -> (String, String) {
    let one = r.len() == 1; let late = !r.is_empty() && r.iter().all(|x| x.stage == Stage::Late); let by = today.saturating_add(WAIT.days()); let first = r.iter().filter_map(|x| x.ask.as_ref()).map(|a| a.last).max().and_then(|t| jiff::Timestamp::from_second(t).ok()).map(|t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).date());
    let subject = format!("{}{}", if late { "Reminder: " } else { "" }, if one { format!("Do you still need {} in Azure?", r[0].name) } else { format!("Do you still need these {} things in Azure?", r.len()) });
    let mut t = String::from("Hello,\n\n"); if late && let Some(d) = first { t += &format!("I wrote on {} about {} in Azure and haven't heard back, so I'm checking again.\n\n", day(d), if one { "something" } else { "some things" }); } t += &if one { "You're down as the owner of something in Azure that looks unused. I can't tell from here why it's being kept, so could you let me know if you still need it?\n\n".to_string() } else { format!("You're down as the owner of {} things in Azure that look unused. I can't tell from here why they're being kept, so could you let me know which ones you still need?\n\n", r.len()) };
    for (n, x) in r.iter().enumerate() { let p = if one { String::new() } else { format!("{}. ", n + 1) }; let i = if one { "" } else { "   " }; t += &format!("{p}{} ({})\n{i}Where: {}\n{i}Why it looks unused: {}\n", x.name, x.what.to_lowercase().replace("ip address", "IP address").replace("nat ", "NAT ").replace("vpn", "VPN").replace("ddos", "DDoS"), x.place, x.why); if let Some(m) = x.monthly { t += &format!("{i}Cost: about {} a month\n", cash(m, cur)); } t.push('\n'); }
    let sum: f64 = r.iter().filter_map(|x| x.monthly).sum(); if !one && sum > 0. { t += &format!("Together they cost about {} a month.\n\n", cash(sum, cur)); }
    t += &format!("{}\n- Keep it, and roughly until when\n- It can go\n- It isn't mine, and whose it might be\n\nIf you can, please let me know by {}.\n\nThank you\n", if one { "Any of these is all I need:" } else { "For each one, any of these is all I need:" }, day(by)); (subject, t)
}
/// An address, if that's what the owner is or if the access review knows one person by that name.
pub fn address(owner: &str, v: &Inventory) -> Option<String> {
    let good = |s: &str| s.len() < 200 && s.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.')) && s.matches('@').count() == 1 && s.chars().all(|c| c.is_ascii_alphanumeric() || "@.-_+'".contains(c)); let o = owner.trim(); if good(o) { return Some(o.into()); }
    let mut l = v.access.who.values().filter(|w| !w.name.is_empty() && w.name.eq_ignore_ascii_case(o) && good(&w.login)); let one = l.next()?; l.next().is_none().then(|| one.login.clone())
}
fn escape(s: &str) -> String { s.replace('\n', "\r\n").bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~@".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
/// Opens the message in a mail program. Windows cuts long links off, so a long one says no.
pub fn mailto(to: &str, subject: &str, body: Option<&str>) -> Option<String> { let u = format!("mailto:{}?subject={}{}", escape(to), escape(subject), body.map_or(String::new(), |b| format!("&body={}", escape(b)))); (u.len() < 1900).then_some(u) }

/// Who might know, where nobody is named: what the tags say, who changed it, and who was given access right there.
pub fn clues(v: &Inventory, id: &str) -> Vec<String> {
    let group = top(id).and_then(|t| t.1).unwrap_or_default(); let mut o = vec![]; let mut seen = BTreeSet::new();
    for x in v.things.iter().filter(|x| x.id == id).chain(v.groups.iter().filter(|g| g.id == group)) { for (k, t) in &x.tags { let k2: String = k.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect(); if ["createdby", "creator", "requestedby", "requester", "team", "department", "costcenter", "costcentre", "project", "application", "app"].contains(&k2.as_str()) && !t.trim().is_empty() && seen.insert(format!("{k2}{t}")) { o.push(format!("{} is tagged {k}: {}.", if x.id == id { "It" } else { "Its resource group" }, t.trim())); } } }
    let mut c: Vec<_> = v.changes.iter().filter(|c| drift::person(c) && !c.by.is_empty() && (c.target.eq_ignore_ascii_case(id) || c.target.to_lowercase().starts_with(&format!("{group}/")) && !group.is_empty())).collect(); c.sort_by_key(|c| (!c.target.eq_ignore_ascii_case(id), std::cmp::Reverse(c.at))); for x in c { if seen.insert(x.by.to_lowercase()) && seen.len() < 12 { o.push(format!("{} changed {} lately.", x.by, if x.target.eq_ignore_ascii_case(id) { "it" } else { "something in the same resource group" })); } }
    if v.access.at != 0 { use crate::access::{Power, Sort}; let a = &v.access; for g in a.given.iter().filter(|g| (g.scope == id || g.scope == group) && a.strength(g).is_some_and(|p| p >= Power::Change)) { if a.who.get(&g.who).is_some_and(|w| w.sort != Sort::Machine && w.sort != Sort::App) && seen.insert(a.name(&g.who).to_lowercase()) { o.push(format!("{} was given access right there.", a.name(&g.who))); } } } o.truncate(6); o
}
/// What to know before one is removed.
pub fn before(v: &Inventory, id: &str) -> Vec<String> {
    let Some(x) = v.things.iter().chain(&v.groups).find(|x| x.id == id) else { return vec![] }; let mut o = vec![]; let c = &v.code;
    if c.states.iter().flat_map(|s| &s.items).any(|i| i.id.eq_ignore_ascii_case(id)) { o.push("Terraform looks after it. Take it out of the code, or the next run makes it again.".into()); } else if c.states.is_empty() { o.push("RuneCloud hasn't read any Terraform state, so check that it isn't in your code.".into()); } else if c.unread() > 0 { o.push("It isn't in the Terraform state RuneCloud read, but some couldn't be read.".into()); }
    let mut on: Vec<&str> = v.things.iter().filter(|y| y.id != x.id && !(x.kind.ends_with("/virtualmachines") && y.kind.ends_with("/networkinterfaces")) && !y.id.starts_with(&format!("{id}/"))).filter(|y| { let mut hit = false; mentions(&y.props, &mut |s| { let l = s.to_lowercase(); hit |= l == id || l.starts_with(&format!("{id}/")); }); hit }).map(|y| y.name.as_str()).collect(); on.sort(); on.dedup(); if !on.is_empty() { o.push(format!("{} still {} at it{}.", on.iter().take(3).copied().collect::<Vec<_>>().join(", "), if on.len() == 1 { "points" } else { "point" }, if on.len() > 3 { format!(", and {} more", on.len() - 3) } else { String::new() })); }
    if let Some(s) = match x.kind.as_str() {
        "microsoft.compute/disks" => Some("A deleted disk can't be got back. A snapshot is cheaper to keep, if there's any doubt."), "microsoft.compute/snapshots" => Some("It may be the only copy left, and it can't be got back."), "microsoft.compute/virtualmachines" => Some("Its disks, network card and address can stay behind and go on costing money. Check that there's a backup."),
        "microsoft.network/publicipaddresses" => Some("The address goes back to Azure. Look for it in DNS and in other people's firewalls first."), "microsoft.network/privateendpoints" => Some("Its DNS record can stay behind."), "microsoft.network/virtualnetworkgateways" => Some("Making one again takes a while, and it gets a new address."), "microsoft.network/expressroutecircuits" => Some("Your provider may bill for its side separately. Tell them too."),
        k if k.ends_with("/resourcegroups") => Some("Azure's search leaves some kinds of things out. Open it in the portal with hidden types shown first."), _ => None } { o.push(s.into()); } o
}
/// The ones that can go, written so someone can be asked to remove them.
pub fn task(v: &Inventory, r: &[&Row], cur: &str) -> String { let mut t = String::from("Remove these from Azure. Their owners agreed.\n"); for x in r { let w = x.ask.as_ref().and_then(|a| a.word.as_ref()); t += &format!("\n- {} ({}), in {}\n  {}\n", x.name, x.what, x.place, x.id); if let Some(m) = x.monthly { t += &format!("  About {} a month\n", cash(m, cur)); } if let (Some(a), Some(w)) = (&x.ask, w) { t += &format!("  Agreed{} on {}{}\n", if a.owner.is_empty() { String::new() } else { format!(" by {}", a.owner) }, date(w.at), if w.note.is_empty() { String::new() } else { format!(": {}", w.note) }); } for b in before(v, &x.id) { t += &format!("  Before: {b}\n"); } } t }
pub fn date(at: i64) -> String { jiff::Timestamp::from_second(at).map_or(String::new(), |t| t.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%-d %B %Y").to_string()) }
/// Where one stands, in a sentence.
pub fn stands(x: &Row) -> String {
    let Some(a) = &x.ask else { return String::new() }; let who = if a.owner.is_empty() { "Someone".to_string() } else { a.owner.clone() }; let mut s = match &a.word { Some(w) => format!("{who} said on {} {}.", date(w.at), match (w.said, w.until) { (Said::Go, _) => "that it can go".to_string(), (Said::Keep, Some(d)) => format!("to keep it until {}", d.strftime("%-d %B %Y")), (Said::Keep, None) => "to keep it".into() }), None if a.times > 0 => format!("{who} was asked on {}{}.", date(a.last), if a.times > 1 { format!(", {} times so far", a.times) } else { String::new() }), None => String::new() };
    if let Some(w) = a.word.as_ref().filter(|w| !w.note.is_empty()) { s += &format!(" \"{}\"", w.note); } if !a.not.is_empty() { if !s.is_empty() { s.push(' '); } s += &format!("{} said it isn't theirs.", a.not.join(", ")); } s
}
fn cell(s: &str) -> String { let s = s.replace(['\t', '\n', '\r'], " "); if s.starts_with(['=', '+', '-', '@']) { format!("'{s}") } else { s } }
pub fn table(r: &[Row], cur: &str) -> String { let mut t = format!("What\tKind\tWhere\tWhy it looks unused\tAbout a month ({cur})\tOwner\tWhere it stands\tMore\tID\n"); for x in r { t += &[x.name.as_str(), &x.what, &x.place, &x.why, &x.monthly.map_or(String::new(), |m| format!("{m:.2}")), x.owner.as_deref().unwrap_or("Nobody"), x.stage.word(), &stands(x), &x.id].map(cell).join("\t"); t.push('\n'); } t }

fn note<'a>(asks: &'a mut Vec<Ask>, v: &Inventory, x: &Row, cur: &str) -> &'a mut Ask { let n = asks.iter().position(|a| a.tenant == v.tenant && a.id == x.id).unwrap_or_else(|| { asks.push(Ask { tenant: v.tenant.clone(), id: x.id.clone(), ..Default::default() }); asks.len() - 1 }); let a = &mut asks[n]; (a.name, a.what, a.why, a.place) = (x.name.clone(), x.what.clone(), x.why.clone(), x.place.clone()); if x.monthly.is_some() { a.monthly = x.monthly; a.cur = cur.into(); } a }
/// Writes down that someone was written to.
pub fn asked(asks: &mut Vec<Ask>, v: &Inventory, r: &[&Row], owner: &str, cur: &str, now: i64) { for x in r { let a = note(asks, v, x, cur); a.owner = owner.into(); a.word = None; if a.times == 0 { a.first = now; } a.last = now; a.times += 1; } }
pub fn answered(asks: &mut Vec<Ask>, v: &Inventory, x: &Row, w: Word, cur: &str) { let a = note(asks, v, x, cur); if let Some(o) = x.owner.as_ref().filter(|_| a.owner.is_empty()) { a.owner = o.clone(); } a.word = Some(w); }
pub fn not_theirs(asks: &mut Vec<Ask>, v: &Inventory, x: &Row, cur: &str) { let a = note(asks, v, x, cur); let who = if a.owner.is_empty() { x.owner.clone().unwrap_or_default() } else { a.owner.clone() }; if !who.is_empty() && !a.not.contains(&who) { a.not.push(who); } a.owner.clear(); a.word = None; a.times = 0; }
pub fn undo(asks: &mut Vec<Ask>, tenant: &str, id: &str) { asks.retain(|a| a.tenant != tenant || a.id != id); }
/// What an owner wants kept, and hasn't come up again yet.
pub fn kept<'a>(asks: &'a [Ask], tenant: &str, today: Date) -> HashMap<&'a str, &'a Ask> { asks.iter().filter(|a| a.tenant == tenant && a.word.as_ref().is_some_and(|w| w.said == Said::Keep && w.until.is_none_or(|d| d > today))).map(|a| (a.id.as_str(), a)).collect() }
