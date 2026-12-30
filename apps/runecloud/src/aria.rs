//! Asks Aria Operations how busy machines have been. It keeps months of that, where vCenter keeps one.
//!
//! It adds to a plan that's already there, and only for machines it can be sure of. It only reads, over the same kind of
//! connection as vCenter: a certificate Windows doesn't trust has to be approved first, and a wrong password is tried once.
use crate::{migrate::{Busy, Plan, Vm}, vmware::{Trouble, Vc}};
use serde_json::{Value, json};
use std::{collections::{BTreeMap, HashMap}, sync::atomic::{AtomicBool, Ordering}};

type Res<T> = Result<T, Trouble>; pub const NAME: &str = "Aria Operations"; /** How far back it's asked about. Aria keeps six months in full unless someone changed that. */ pub const DAYS: i64 = 180;
/// One machine, as Aria knows it.
#[derive(Debug, Clone, PartialEq)] pub struct Seen { pub name: String, /** What vCenter calls it, like vm-123. */ pub id: String, pub busy: Option<Busy>, at: String }
pub struct Ops { vc: Vc, token: String, old: bool }
fn odd() -> Trouble { "That address answered, but not like Aria Operations.".into() }

impl Ops {
    pub fn new(address: &str, print: Option<String>) -> Result<Self, String> { Ok(Self { vc: Vc::of(NAME, address, print).map_err(|_| "Give the address of Aria Operations, like aria.contoso.com.")?, token: String::new(), old: false }) }
    #[cfg(any(test, feature = "pretend"))] pub fn pretend(port: u16) -> Self { let mut vc = Vc::pretend(port); vc.kind = NAME; Self { vc, token: String::new(), old: false } }
    fn ask(&mut self, how: &str, path: &str, body: Option<&Value>) -> Res<Value> {
        let b = body.map_or(String::new(), Value::to_string); let first = format!("{how} /suite-api/api/{path}"); let heads = |s: &Self| format!("Content-Type: application/json\r\nAccept: application/json\r\n{}", if s.token.is_empty() { String::new() } else { format!("Authorization: {} {}\r\n", if s.old { "vRealizeOpsToken" } else { "OpsToken" }, s.token) }); let enter = path.starts_with("auth/token/acquire");
        // A line left open may have been closed at the other end. Everything but signing in can be asked again.
        let h = heads(self); let r = match self.vc.send(&first, &h, &b) { Err((true, _)) if !enter => { self.vc.drop_line(); self.vc.send(&first, &h, &b) } r => r }; let (code, t) = r.map_err(|e| { self.vc.drop_line(); e.1 })?; crate::logs::say(if code < 300 { crate::logs::Level::Info } else { crate::logs::Level::Warn }, "web", &format!("{NAME} {} answered {code}", path.split('?').next().unwrap_or("")));
        // Older versions only know the older word for the same token.
        if code == 401 && !enter && !self.old { self.old = true; return self.ask(how, path, body); }
        match code { 200..=299 => if t.trim().is_empty() { Ok(Value::Null) } else { serde_json::from_str(&t).map_err(|_| odd()) }, 401 if enter => Err("Aria Operations didn't accept that name and password. RuneCloud won't try again by itself, so the account doesn't get locked. If it's a company account, check where it signs in from: that's the name in the list on Aria's own sign-in page.".into()), 401 => Err("Aria Operations signed RuneCloud out. Try again.".into()), 403 => Err("That account isn't allowed to read this. Give it Aria's ReadOnly role, for all objects.".into()), 404 => Err(odd()), _ => { let v: Value = serde_json::from_str(&t).unwrap_or(Value::Null); let m: String = v["message"].as_str().unwrap_or("").lines().next().unwrap_or("").chars().take(200).collect(); Err(Trouble::Said(if m.is_empty() { format!("Aria Operations answered with error {code}.") } else { format!("Aria Operations refused, with error {code}. It said: {m}") })) } }
    }
    pub fn sign_in(&mut self, user: &str, source: &str, secret: &str) -> Res<()> { let s = source.trim(); let v = self.ask("POST", "auth/token/acquire", Some(&json!({ "username": user, "password": secret, "authSource": if s.is_empty() { "local" } else { s } })))?; self.token = v["token"].as_str().filter(|t| !t.is_empty() && t.chars().all(|c| c.is_ascii_graphic())).ok_or_else(odd)?.into(); Ok(()) }
    pub fn sign_out(&mut self) { if !self.token.is_empty() { self.ask("POST", "auth/token/release", None).ok(); } self.token.clear(); self.vc.drop_line(); }
    /// Every machine it knows, without how busy it's been.
    pub fn machines(&mut self, stop: &AtomicBool, say: &dyn Fn(String)) -> Res<Vec<Seen>> {
        let mut o: Vec<Seen> = vec![]; for page in 0..200 {
            if stop.load(Ordering::Relaxed) { return Err(Trouble::Stopped); } let v = self.ask("GET", &format!("resources?adapterKind=VMWARE&resourceKind=VirtualMachine&page={page}&pageSize=1000"), None)?; let l = v["resourceList"].as_array().ok_or_else(odd)?; let all = v["pageInfo"]["totalCount"].as_u64().unwrap_or(0) as usize; let n = l.len();
            o.extend(l.iter().filter_map(|r| { let k = &r["resourceKey"]; let id = k["resourceIdentifiers"].as_array().into_iter().flatten().find(|i| i["identifierType"]["name"] == "VMEntityObjectID").and_then(|i| i["value"].as_str()).unwrap_or(""); Some(Seen { at: r["identifier"].as_str()?.into(), name: k["name"].as_str()?.into(), id: id.into(), busy: None }) })); say(format!("Finding machines, {} so far.", o.len())); if n == 0 || o.len() >= all { break; }
        } Ok(o)
    }
    /// The busiest five minutes of every hour, for half a year.
    pub fn busy(&mut self, l: &mut [Seen], stop: &AtomicBool, say: &dyn Fn(String)) -> Res<()> {
        let now = jiff::Timestamp::now().as_millisecond(); let all = l.len(); let mut done = 0; for some in l.chunks_mut(20) {
            if stop.load(Ordering::Relaxed) { return Err(Trouble::Stopped); } let v = self.ask("POST", "resources/stats/query", Some(&json!({ "resourceId": some.iter().map(|s| s.at.as_str()).collect::<Vec<_>>(), "statKey": ["cpu|usage_average", "mem|usage_average"], "begin": now - DAYS * 86_400_000, "end": now, "rollUpType": "MAX", "intervalType": "HOURS", "intervalQuantifier": 1 })))?; let got: HashMap<&str, &Value> = v["values"].as_array().ok_or_else(odd)?.iter().filter_map(|x| Some((x["resourceId"].as_str()?, x))).collect();
            for s in some.iter_mut() { s.busy = got.get(s.at.as_str()).and_then(|x| used(&x["stat-list"]["stat"])); } done += some.len(); say(format!("Reading half a year of use, {done} of {all}."));
        } Ok(())
    }
}
/// Out of one machine's figures. It takes both, or it can't be sized by them.
fn used(v: &Value) -> Option<Busy> {
    let of = |k: &str| -> Option<Vec<(f64, i64)>> { let s = v.as_array()?.iter().find(|s| s["statKey"]["key"] == k)?; let t = s["timestamps"].as_array()?; let l: Vec<(f64, i64)> = s["data"].as_array()?.iter().zip(t).filter_map(|(d, t)| Some(((d.as_f64().filter(|d| d.is_finite() && *d >= 0.)? / 100.).min(1.), t.as_i64()? / 1000))).collect(); (l.len() >= 24).then_some(l) };
    let (mut c, mut m) = (of("cpu|usage_average")?, of("mem|usage_average")?); let days = c.len().min(m.len()) as f64 / 24.; let at = |l: &mut Vec<(f64, i64)>| { l.sort_by(|a, b| a.0.total_cmp(&b.0)); l[((l.len() as f64 * 0.95).ceil() as usize).clamp(1, l.len()) - 1].0 }; let (cpu, mem) = (at(&mut c), at(&mut m)); let (top, when) = *c.last()?; (cpu > 0. && mem > 0.).then_some(Busy { cpu, mem, days, top, top_at: when, from: NAME.into() })
}
/// What a plan says about figures it doesn't have.
const ABOUT: [&str; 4] = ["Aria Operations ", "vCenter kept nothing", "How busy the machines", "This is one ESXi host"];
/// How it went, machine by machine.
#[derive(Debug, Clone, Default, PartialEq)] pub struct Match { pub learned: usize, /** More than one has this name, and it can't be told which is which. */ pub twins: usize, /** Aria has the name, but for what looks like another machine. */ pub other: usize, pub unknown: usize, /** Known, with nothing kept about it, or less than vCenter had. */ pub bare: usize }
/// Which of Aria's machines this is, if that's certain. Names go first, because vCenter's own numbers repeat from one vCenter to the next.
fn which<'a>(v: &Vm, by: &HashMap<String, Vec<&'a Seen>>) -> Result<&'a Seen, fn(&mut Match)> { let Some(l) = by.get(&v.name.to_lowercase()) else { return Err(|m| m.unknown += 1) }; let same: Vec<_> = l.iter().filter(|s| !v.id.is_empty() && s.id == v.id).collect(); match (&same[..], &l[..]) { ([s], _) => Ok(s), ([], [s]) if v.id.is_empty() || s.id.is_empty() => Ok(s), ([], [_]) => Err(|m| m.other += 1), _ => Err(|m| m.twins += 1) } }
fn sorted(l: &[Seen]) -> HashMap<String, Vec<&Seen>> { let mut by: HashMap<String, Vec<&Seen>> = HashMap::new(); for s in l { by.entry(s.name.to_lowercase()).or_default().push(s); } by }
/// Puts what Aria knows into the plan. Nothing that's unsure goes in, and all of it is said.
pub fn learn(p: &mut Plan, l: &[Seen]) -> Match {
    let by = sorted(l); let mut m = Match::default(); for v in p.vms.iter_mut().filter(|v| v.on) { match which(v, &by) { Err(f) => f(&mut m), Ok(s) => match &s.busy { Some(b) if v.busy.as_ref().is_none_or(|o| o.from == NAME || b.days >= o.days) => { v.busy = Some(b.clone()); m.learned += 1; } _ => m.bare += 1 } } }
    p.missing.retain(|s| !ABOUT.iter().any(|k| s.starts_with(k))); let none = p.vms.iter().filter(|v| v.on && v.busy.is_none()).count(); let n = |k: usize, s: &str| if k == 1 { format!("1 machine {s}") } else { format!("{k} machines {s}") }; let mut why = vec![]; if m.unknown > 0 { why.push(n(m.unknown, "it doesn't know")); } if m.bare > 0 { why.push(n(m.bare, "it kept too little about")); } if m.twins > 0 { why.push(n(m.twins, "whose name it has more than once")); } if m.other > 0 { why.push(n(m.other, "whose name it has for what looks like another machine")); }
    if !why.is_empty() { p.missing.push(format!("Aria Operations didn't help with everything: {}.{}", why.join(", "), if none > 0 { format!(" {} by what {} now.", if none == 1 { "One of the running machines is sized".into() } else { format!("{none} of the running machines are sized") }, if none == 1 { "it has" } else { "they have" }) } else { " Those keep vCenter's figures.".into() })); } m
}
/// A newer list of the same machines keeps what Aria said about them. Gives how many.
pub fn carry(p: &mut Plan, old: &Plan) -> usize { let had: HashMap<&str, &Busy> = old.vms.iter().filter_map(|v| Some((v.key.as_str(), v.busy.as_ref().filter(|b| b.from == NAME)?))).collect(); let mut n = 0; for v in &mut p.vms { if let Some(b) = had.get(v.key.as_str()) { v.busy = Some((*b).clone()); n += 1; } } if n > 0 && p.vms.iter().all(|v| !v.on || v.busy.is_some()) { p.missing.retain(|s| !ABOUT.iter().any(|k| s.starts_with(k))); } n }
/// Signs in, reads what the plan needs and signs out again, however it went.
pub fn gather(mut z: Ops, p: &Plan, user: &str, source: &str, secret: &str, stop: &AtomicBool, say: &dyn Fn(String)) -> Res<Vec<Seen>> {
    say("Connecting.".into()); z.sign_in(user, source, secret)?; let r = (|| { let mut l = z.machines(stop, say)?; if l.is_empty() { return Err("That account doesn't see any virtual machines in Aria Operations. Give it the ReadOnly role, for all objects.".into()); }
        // Only the machines in the plan are asked about.
        let want: BTreeMap<String, ()> = { let by = sorted(&l); p.vms.iter().filter(|v| v.on).filter_map(|v| which(v, &by).ok()).map(|s| (s.at.clone(), ())).collect() }; let (mut mine, rest): (Vec<Seen>, Vec<Seen>) = l.drain(..).partition(|s| want.contains_key(&s.at)); z.busy(&mut mine, stop, say)?; mine.extend(rest); Ok(mine) })(); z.sign_out(); r
}
