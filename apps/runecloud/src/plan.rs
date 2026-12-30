//! Reads a Terraform plan and says what it would really do.
use crate::{price::{Bill, Need, need}, tools::{self, Kind}};
use crate::rules::{Block, Rules, fits, ports_ok};
use serde_json::Value;
use std::{collections::HashMap, fmt::Write as _, path::Path};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub enum Act { Destroy, Replace, Forget, Unknown, Change, Create, Import, Move, Read }
impl Act { pub fn word(self) -> &'static str { match self { Act::Destroy => "Destroyed", Act::Replace => "Replaced", Act::Forget => "Let go", Act::Unknown => "Unknown", Act::Change => "Changed", Act::Create => "Created", Act::Import => "Imported", Act::Move => "Moved", Act::Read => "Looked up" } } }
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub enum Level { /** Don't apply this as it is. */ Stop, /** Someone should look. */ Look, /** The plan doesn't say, so it wasn't checked. */ Unsure }
impl Level { pub fn word(self) -> &'static str { match self { Level::Stop => "Stop", Level::Look => "Look", Level::Unsure => "Couldn't check" } } }
#[derive(Debug, Clone, PartialEq)] pub struct Flag { pub level: Level, pub address: String, pub text: String }
/// One setting, before and after.
#[derive(Debug, Clone, PartialEq)] pub struct Line { pub path: String, pub was: Option<String>, pub now: Option<String>, /** This setting is why it has to be replaced. */ pub forces: bool }
#[derive(Debug, Clone, PartialEq)] pub struct Item { pub act: Act, pub address: String, pub from: Option<String>, pub kind: String, pub name: String, pub why: String, pub lines: Vec<Line>, /** Only tags change. */ pub noise: bool, pub made_first: bool, /** What it takes to price it, before and after. */ pub needs: (Need, Need) }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Plan { pub file: String, pub version: String, pub at: String, pub items: Vec<Item>, /** Changed outside Terraform since last time. */ pub drift: Vec<Item>, pub outputs: Vec<(String, String)>, pub flags: Vec<Flag>, pub same: usize, pub rules: String, /** What it does to the bill, once that's been looked up. */ pub bill: Option<Bill> }

/// Opens a plan saved as JSON, or a saved plan file by way of `terraform show`.
pub fn open(p: &Path, rules: &Rules, ranges: &[(String, String)]) -> Result<Plan, String> {
    let b = std::fs::read(p).map_err(|e| format!("The file couldn't be read: {e}"))?; let b = b.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&b);
    // PowerShell's > writes UTF-16.
    let text = if b.starts_with(&[0xff, 0xfe]) { String::from_utf16_lossy(&b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()).into_bytes() } else { b.to_vec() };
    let v: Value = if text.starts_with(b"PK") { shown(p)? } else { serde_json::from_slice(&text).map_err(|_| "That isn't a Terraform plan. Save one with: terraform plan -out=plan.tfplan".to_string())? };
    let mut x = read(&v, rules, ranges)?; x.file = p.file_name().unwrap_or_default().to_string_lossy().into(); Ok(x)
}
/// Terraform and OpenTofu each open their own plans, so whichever is here gets a go.
fn shown(p: &Path) -> Result<Value, String> {
    let full = std::path::absolute(p).map_err(|e| e.to_string())?; let mut said = vec![];
    for k in [Kind::Terraform, Kind::Tofu] {
        let Some(mut c) = tools::command(k) else { continue }; let o = match c.env("CHECKPOINT_DISABLE", "1").args(["show", "-json", "-no-color"]).arg(&full).current_dir(full.parent().unwrap_or(Path::new("."))).output() { Ok(o) => o, Err(e) => { said.push(format!("{} wouldn't start: {e}.", k.name())); continue; } };
        if o.status.success() { return serde_json::from_slice(&o.stdout).map_err(|_| format!("{}'s answer made no sense.", k.name())); }
        let e = String::from_utf8_lossy(&o.stderr); said.push(format!("{} said: {}", k.name(), e.lines().map(|l| l.trim_matches(['│', '╷', '╵', ' '])).find(|l| !l.is_empty()).unwrap_or("nothing")));
    }
    Err(if said.is_empty() { "It takes Terraform or OpenTofu to open this kind of file, and neither is on this PC. Setup can install one. Or save it as JSON where you made it: terraform show -json plan.tfplan > plan.json".into() } else { format!("It couldn't be opened. Keep the plan in the folder it was made in, after terraform init. {}", said.join(" ")) })
}

fn s(v: &Value) -> &str { v.as_str().unwrap_or("") }
fn empty(v: &Value) -> bool { match v { Value::Null => true, Value::String(s) => s.is_empty(), Value::Array(a) => a.is_empty(), Value::Object(o) => o.is_empty(), _ => false } }
fn short(v: &Value) -> String { match v { Value::String(s) => s.clone(), Value::Null => "nothing".into(), v => hush(v).to_string() } }
/// True where any part of this is marked.
fn marked(m: &Value) -> bool { match m { Value::Bool(b) => *b, Value::Array(a) => a.iter().any(marked), Value::Object(o) => o.values().any(marked), _ => false } }
const HIDDEN: &str = "(hidden)"; const LATER: &str = "(known after apply)";

struct Diff<'a> { lines: Vec<Line>, forces: Vec<&'a [Value]> }
impl Diff<'_> {
    fn put(&mut self, path: &[Value], was: Option<String>, now: Option<String>) { let forces = self.forces.iter().any(|f| f.starts_with(path) || path.starts_with(f)); self.lines.push(Line { path: say_path(path), was, now, forces }); }
    /// `ms` and `ns` mark what's secret before and after, `u` what isn't known yet.
    fn go(&mut self, path: &mut Vec<Value>, was: &Value, now: &Value, ms: &Value, ns: &Value, u: &Value) {
        let secret = *ms == true || *ns == true; if *u == true { let w = if secret || marked(ms) { HIDDEN.into() } else { short(was) }; return self.put(path, (!empty(was)).then_some(w), Some(LATER.into())); }
        if was == now && !marked(u) || empty(was) && empty(now) && !marked(u) { return; }
        if secret { return self.put(path, (!empty(was)).then(|| HIDDEN.into()), (!empty(now)).then(|| HIDDEN.into())); }
        match (was, now) {
            (Value::Object(_) | Value::Null, Value::Object(_) | Value::Null) => {
                let none = serde_json::Map::new(); let (a, b) = (was.as_object().unwrap_or(&none), now.as_object().unwrap_or(&none)); let mut keys: Vec<&String> = a.keys().chain(b.keys()).chain(u.as_object().into_iter().flat_map(|o| o.keys())).collect(); keys.sort(); keys.dedup();
                for k in keys { path.push(Value::from(k.as_str())); self.go(path, a.get(k).unwrap_or(&Value::Null), b.get(k).unwrap_or(&Value::Null), &ms[k], &ns[k], &u[k]); path.pop(); }
            }
            (Value::Array(_) | Value::Null, Value::Array(_) | Value::Null) => {
                let none = vec![]; let (a, b) = (was.as_array().unwrap_or(&none), now.as_array().unwrap_or(&none)); let named = |v: &[Value]| !v.is_empty() && v.iter().all(|x| x["name"].is_string()); let rows = a.iter().chain(b).any(Value::is_object);
                if !rows && !marked(ms) && !marked(ns) && !marked(u) { let j = |v: &[Value]| (!v.is_empty()).then(|| v.iter().map(short).collect::<Vec<_>>().join(", ")); let (x, y) = (j(a), j(b)); if x != y { self.put(path, x, y); } return; }
                // Blocks with names are matched by name, because Terraform keeps no order for them.
                if (named(a) || a.is_empty()) && (named(b) || b.is_empty()) && (named(a) || named(b)) {
                    let mut seen: Vec<&str> = a.iter().chain(b).map(|x| s(&x["name"])).collect(); seen.sort(); seen.dedup();
                    for n in seen { let (i, k) = (a.iter().position(|x| x["name"] == n), b.iter().position(|x| x["name"] == n)); path.push(Value::from(n)); self.go(path, i.map_or(&Value::Null, |i| &a[i]), k.map_or(&Value::Null, |k| &b[k]), i.map_or(&Value::Null, |i| &ms[i]), k.map_or(&Value::Null, |k| &ns[k]), k.map_or(&Value::Null, |k| &u[k])); path.pop(); } return;
                }
                for i in 0..a.len().max(b.len()).max(u.as_array().map_or(0, Vec::len)) { path.push(Value::from(i)); self.go(path, a.get(i).unwrap_or(&Value::Null), b.get(i).unwrap_or(&Value::Null), &ms[i], &ns[i], &u[i]); path.pop(); }
            }
            _ => { let f = |v: &Value, m: &Value| (!empty(v)).then(|| if marked(m) { HIDDEN.into() } else { short(v) }); self.put(path, f(was, ms), f(now, ns)); }
        }
    }
}
fn say_path(p: &[Value]) -> String { let mut o = String::new(); for x in p { match x { Value::Number(n) if o.is_empty() || !n.is_u64() => { write!(o, "{n}").ok(); } Value::Number(n) => { if n.as_u64() != Some(0) { write!(o, " {}", n.as_u64().unwrap_or(0) + 1).ok(); } } x => { if !o.is_empty() { o.push_str(", "); } o.push_str(s(x)); } } } o }
fn lines(c: &Value) -> Vec<Line> { let forces: Vec<&[Value]> = c["replace_paths"].as_array().into_iter().flatten().filter_map(|p| p.as_array().map(Vec::as_slice)).collect(); let mut d = Diff { lines: vec![], forces }; d.go(&mut vec![], &c["before"], &c["after"], &c["before_sensitive"], &c["after_sensitive"], &c["after_unknown"]); let mut l = d.lines; l.sort_by_key(|l| !l.forces); l }

/// Whether a setting's name says it holds a secret, whatever Terraform thinks.
pub fn secretive(k: &str) -> bool { let k = k.to_lowercase().replace(['_', '-', '.', ' '], ""); ["password", "passwd", "secret", "token", "privatekey", "accesskey", "accountkey", "sharedkey", "apikey", "connectionstring", "sasurl", "credential", "customdata"].iter().any(|w| k.contains(w)) && !["name", "id", "enabled", "expiration", "version", "uri", "days", "length"].iter().any(|w| k.ends_with(w)) }
/// Hides what's named like a secret, all the way down.
pub fn hush(v: &Value) -> Value { match v { Value::Object(o) => o.iter().map(|(k, v)| (k.clone(), if secretive(k) && !empty(v) && !v.is_boolean() { HIDDEN.into() } else { hush(v) })).collect(), Value::Array(a) => a.iter().map(hush).collect(), v => v.clone() } }
/// Terraform marks a secret where it came in, but not always where it was copied to. So everything marked once,
/// anywhere, is gathered here and hidden everywhere.
fn secrets(v: &Value, m: &Value, out: &mut Vec<String>) {
    match (v, m) { (Value::Object(o), Value::Object(k)) => for (n, m) in k { if let Some(v) = o.get(n) { secrets(v, m, out); } }, (Value::Array(a), Value::Array(b)) => for (v, m) in a.iter().zip(b) { secrets(v, m, out); }, (v, Value::Bool(true)) => match v { Value::Object(o) => o.values().for_each(|v| secrets(v, m, out)), Value::Array(a) => a.iter().for_each(|v| secrets(v, m, out)), Value::String(s) if s.len() >= 4 => { out.push(s.clone()); let e = Value::from(s.as_str()).to_string(); out.push(e[1..e.len() - 1].into()); } _ => {} }, _ => {} }
}
fn cover(p: &mut Plan, secret: &[String]) {
    let hide = |t: &mut String| for x in secret { if t.contains(x.as_str()) { *t = t.replace(x.as_str(), HIDDEN); } };
    for i in p.items.iter_mut().chain(&mut p.drift) { hide(&mut i.name); hide(&mut i.address); for l in &mut i.lines { let bad = l.path.rsplit(", ").next().is_some_and(secretive); for v in [&mut l.was, &mut l.now].into_iter().flatten() { if bad && v != LATER && v != "true" && v != "false" { *v = HIDDEN.into(); } else { hide(v); } } } } for f in &mut p.flags { hide(&mut f.text); hide(&mut f.address); }
}

/// An address without the numbers and names in brackets.
fn bare(a: &str) -> String { let mut deep = 0; a.chars().filter(|c| { if *c == '[' { deep += 1; } let keep = deep == 0; if *c == ']' { deep -= 1; } keep }).collect() }
/// Where each database server is, because a database only names its server. By the server's name, and by the address of what refers to it.
fn homes(v: &Value) -> HashMap<String, String> {
    const S: &str = "azurerm_mssql_server"; let mut m: HashMap<String, String> = HashMap::new(); /* Two in different places under one name say nothing. */ let mut keep = |k: String, p: &str| { let e = m.entry(k).or_insert_with(|| p.into()); if e.to_lowercase().replace(' ', "") != p.to_lowercase().replace(' ', "") { e.clear(); } }; let mut put = |addr: &str, name: &str, place: &str| if !place.is_empty() { if !name.is_empty() { keep(format!("name {}", name.to_lowercase()), place); } keep(bare(addr), place); };
    fn known(v: &Value, put: &mut dyn FnMut(&str, &str, &str)) { for r in v["resources"].as_array().into_iter().flatten().filter(|r| r["type"] == S) { put(s(&r["address"]), s(&r["values"]["name"]), s(&r["values"]["location"])); } for c in v["child_modules"].as_array().into_iter().flatten() { known(c, put); } }
    known(&v["prior_state"]["values"]["root_module"], &mut put); for r in v["resource_changes"].as_array().into_iter().flatten().filter(|r| r["type"] == S) { let c = &r["change"]; let x = if c["after"].is_object() { &c["after"] } else { &c["before"] }; put(s(&r["address"]), s(&x["name"]), s(&x["location"])); }
    // For a server that isn't there yet, the code says which one is meant.
    fn code(v: &Value, at: &str, out: &mut Vec<(String, String)>) { for r in v["resources"].as_array().into_iter().flatten().filter(|r| r["type"] == "azurerm_mssql_database") { if let Some(x) = r["expressions"]["server_id"]["references"].as_array().into_iter().flatten().filter_map(Value::as_str).find(|x| x.starts_with(S) && x.split('.').count() == 2) { out.push((format!("{at}{}", s(&r["address"])), format!("{at}{x}"))); } } for (n, c) in v["module_calls"].as_object().into_iter().flatten() { code(&c["module"], &format!("{at}module.{n}."), out); } }
    let mut l = vec![]; code(&v["configuration"]["root_module"], "", &mut l); for (db, server) in l { if let Some(p) = m.get(&bare(&server)).cloned() { m.insert(db, p); } } m
}
fn item(r: &Value, homes: &HashMap<String, String>) -> Item {
    let c = &r["change"]; let a: Vec<&str> = c["actions"].as_array().into_iter().flatten().map(s).collect(); let from = r["previous_address"].as_str().filter(|p| *p != s(&r["address"])).map(String::from);
    let act = match a.as_slice() { ["delete"] => Act::Destroy, ["delete", "create"] | ["create", "delete"] => Act::Replace, ["create"] => Act::Create, ["update"] => Act::Change, ["read"] => Act::Read, ["forget"] => Act::Forget, ["no-op"] if !c["importing"].is_null() => Act::Import, ["no-op"] if from.is_some() => Act::Move, ["no-op"] => Act::Read, _ => Act::Unknown };
    let kind = s(&r["type"]).to_string(); let l = if act == Act::Destroy || act == Act::Forget { vec![] } else { lines(c) }; let noise = act == Act::Change && !l.is_empty() && l.iter().all(|l| l.path == "tags" || l.path == "tags_all" || l.path.starts_with("tags, ") || l.path.starts_with("tags_all, "));
    let why = match s(&r["action_reason"]) { "replace_because_tainted" => "Terraform marked it as broken", "replace_because_cannot_update" => "This setting can't be changed in place", "replace_by_request" => "Someone asked for it to be replaced", "delete_because_no_resource_config" => "It's no longer in the code", "delete_because_no_module" => "Its module is no longer in the code", "delete_because_wrong_repetition" => "The code now makes it a different way (count or for_each)", "delete_because_count_index" => "The count went down", "delete_because_each_key" => "Its key is no longer in for_each", _ => "" };
    let (k, azapi) = (plain_kind(r), kind.starts_with("azapi_")); let side = |v: &Value, u: &Value| { let mut with = None; if k == "azurerm_mssql_database" && v.is_object() { let id = s(&v["server_id"]); let addr = bare(s(&r["address"])); if let Some(p) = homes.get(&format!("name {}", id.rsplit('/').next().unwrap_or("").to_lowercase())).filter(|_| !id.is_empty()).or_else(|| homes.get(&addr)) { let mut x = v.clone(); x[crate::price::HOME] = p.as_str().into(); with = Some(x); } } let v = with.as_ref().unwrap_or(v); match need(&k, v, u) { Need::Parts(..) if azapi => need("azapi_resource", v, u), n => n } }; let needs = (side(&c["before"], &Value::Null), side(&c["after"], &c["after_unknown"]));
    let name = [&c["after"]["name"], &c["before"]["name"]].into_iter().find_map(Value::as_str).unwrap_or(s(&r["name"])).to_string(); let mut why = why.to_string(); if r["deposed"].is_string() { why = "An old copy left from an earlier replace".into(); }
    Item { act, address: s(&r["address"]).into(), from, kind, name, why, lines: l, noise, made_first: a.first() == Some(&"create"), needs }
}

/// The azurerm name for something made with azapi, so one rule covers both.
fn plain_kind(r: &Value) -> String {
    let k = s(&r["type"]); if !k.starts_with("azapi_") { return k.into(); } let c = &r["change"]; let t = c["after"]["type"].as_str().or(c["before"]["type"].as_str()).unwrap_or("").split('@').next().unwrap_or("").to_lowercase();
    let known = [("microsoft.resources/resourcegroups", "azurerm_resource_group"), ("microsoft.network/virtualnetworks", "azurerm_virtual_network"), ("microsoft.network/virtualnetworks/subnets", "azurerm_subnet"), ("microsoft.network/networksecuritygroups", "azurerm_network_security_group"), ("microsoft.network/networksecuritygroups/securityrules", "azurerm_network_security_rule"), ("microsoft.keyvault/vaults", "azurerm_key_vault"), ("microsoft.storage/storageaccounts", "azurerm_storage_account"), ("microsoft.sql/servers", "azurerm_mssql_server"), ("microsoft.sql/servers/databases", "azurerm_mssql_database"), ("microsoft.network/publicipaddresses", "azurerm_public_ip"), ("microsoft.network/privateendpoints", "azurerm_private_endpoint"), ("microsoft.network/virtualhubs", "azurerm_virtual_hub"), ("microsoft.network/azurefirewalls", "azurerm_firewall"), ("microsoft.subscription/aliases", "azurerm_subscription"), ("microsoft.cognitiveservices/accounts", "azurerm_cognitive_account"), ("microsoft.authorization/roleassignments", "azurerm_role_assignment"), ("microsoft.management/managementgroups", "azurerm_management_group")];
    known.iter().find(|x| x.0 == t).map_or(k.into(), |x| x.1.into())
}
pub fn read(v: &Value, rules: &Rules, ranges: &[(String, String)]) -> Result<Plan, String> {
    let f = s(&v["format_version"]); if f.is_empty() || !v["resource_changes"].is_array() && v["planned_values"].is_null() { return Err(if v["values"].is_object() || v["serial"].is_number() { "That's Terraform's state, not a plan. Save one with: terraform plan -out=plan.tfplan".into() } else { "That isn't a Terraform plan. Save one with: terraform plan -out=plan.tfplan".into() }); }
    if !f.starts_with("1.") { return Err(format!("This plan is in a newer form ({f}) than RuneCloud knows. It wasn't read, so nothing is missed.")); }
    let mut p = Plan { version: s(&v["terraform_version"]).into(), at: s(&v["timestamp"]).into(), rules: rules.name.clone(), ..Default::default() }; let mut fl: Vec<Flag> = vec![]; let mut flag = |level, a: &str, text: String| { let f = Flag { level, address: a.into(), text }; if !fl.contains(&f) { fl.push(f) } };
    if v["errored"] == true { flag(Level::Stop, "", "Planning failed partway, so this plan is not the whole story.".into()); } if v["complete"] == false { flag(Level::Look, "", "Terraform says this plan isn't complete. It'll need another plan and apply afterwards.".into()); }
    if let Some(n) = v["deferred_changes"].as_array().map(Vec::len).filter(|n| *n > 0) { flag(Level::Unsure, "", format!("{n} more {} put off until later and couldn't be checked.", if n == 1 { "change was" } else { "changes were" })); }
    let homes = homes(&v); let mut nets: Vec<(String, Block)> = vec![];
    for r in v["resource_changes"].as_array().into_iter().flatten() {
        let quiet = r["change"]["actions"] == serde_json::json!(["no-op"]) && r["change"]["importing"].is_null() && r["previous_address"].is_null(); if quiet { p.same += 1; }
        if s(&r["mode"]) == "data" && !matches!(item(r, &homes).act, Act::Unknown) { continue; } let i = item(r, &homes); check(r, &i, quiet, rules, ranges, &mut nets, &mut flag); if !quiet { p.items.push(i); }
    }
    p.drift = v["resource_drift"].as_array().into_iter().flatten().map(|r| item(r, &homes)).filter(|i| i.act != Act::Read).collect(); for d in &p.drift { flag(Level::Look, &d.address, if d.act == Act::Destroy { "It was deleted outside Terraform.".into() } else { format!("Someone changed it outside Terraform: {}.", names(&d.lines)) }); }
    for c in v["checks"].as_array().into_iter().flatten() { let a = s(&c["address"]["to_display"]); let m: Vec<&str> = c["instances"].as_array().into_iter().flatten().flat_map(|i| i["problems"].as_array().into_iter().flatten()).map(|m| s(&m["message"])).collect(); match s(&c["status"]) { "fail" | "error" => flag(Level::Stop, a, format!("One of your own checks failed. {}", m.join(" "))), "unknown" => flag(Level::Unsure, a, "One of your own checks can't be answered until after the apply.".into()), _ => {} } }
    for (k, c) in v["output_changes"].as_object().into_iter().flatten() { let a = &c["actions"]; if *a != serde_json::json!(["no-op"]) { p.outputs.push((k.clone(), match s(&a[0]) { "create" => "New", "delete" => "Gone", _ => "Changed" }.into())); } }
    fl.sort_by(|a, b| (a.level, &a.address).cmp(&(b.level, &b.address))); p.flags = fl; p.items.sort_by(|a, b| (a.noise, a.act, &a.address).cmp(&(b.noise, b.act, &b.address)));
    let mut hidden = vec![]; for r in v["resource_changes"].as_array().into_iter().chain(v["resource_drift"].as_array()).flatten() { let c = &r["change"]; secrets(&c["before"], &c["before_sensitive"], &mut hidden); secrets(&c["after"], &c["after_sensitive"], &mut hidden); } hidden.sort_by_key(|s| std::cmp::Reverse(s.len())); hidden.dedup(); cover(&mut p, &hidden); Ok(p)
}
fn names(l: &[Line]) -> String { let mut n: Vec<&str> = l.iter().map(|l| l.path.as_str()).collect(); n.dedup(); let k = n.len(); let w = n.into_iter().take(3).collect::<Vec<_>>().join("; "); if k == 0 { "nothing RuneCloud can show".into() } else if k > 3 { format!("{w} and {} more", k - 3) } else { w } }

/// A setting from the plan: what it will be, or that nobody knows yet.
enum Will<'a> { Be(&'a Value), Later }
fn will<'a>(c: &'a Value, path: &[&str]) -> Will<'a> { let (mut a, mut u) = (&c["after"], &c["after_unknown"]); for k in path { if *u == true { return Will::Later; } if let Ok(i) = k.parse::<usize>() { a = &a[i]; u = &u[i]; } else { a = &a[*k]; u = &u[*k]; } } if marked(u) { Will::Later } else { Will::Be(a) } }
fn all(v: &Value) -> Vec<&Value> { match v { Value::Array(a) => a.iter().collect(), Value::Null => vec![], v => vec![v] } }

fn check(r: &Value, i: &Item, quiet: bool, rules: &Rules, ranges: &[(String, String)], nets: &mut Vec<(String, Block)>, flag: &mut impl FnMut(Level, &str, String)) {
    let (c, a, k) = (&r["change"], i.address.as_str(), plain_kind(r)); let precious = rules.precious.contains(&k); let azapi = i.kind.starts_with("azapi_");
    match i.act {
        Act::Unknown => flag(Level::Unsure, a, format!("The plan does something RuneCloud doesn't know: {}.", c["actions"])),
        Act::Destroy if precious => flag(Level::Stop, a, "This would be destroyed, and Terraform can't bring back what's in it.".into()), Act::Destroy => flag(Level::Look, a, "This would be destroyed.".into()),
        Act::Replace => { let f: Vec<&str> = i.lines.iter().filter(|l| l.forces).map(|l| l.path.as_str()).collect(); let why = if f.is_empty() { if i.why.is_empty() { String::new() } else { format!(" {}.", i.why) } } else { format!(" Because of {}.", f.join("; ")) }; flag(if precious { Level::Stop } else { Level::Look }, a, format!("This would be destroyed and made again{}.{why}", if precious { ", losing what's in it" } else { "" })) }
        Act::Forget => flag(Level::Look, a, "Terraform would stop looking after this, and leave it running.".into()), _ => {}
    }
    if matches!(i.act, Act::Destroy | Act::Forget | Act::Unknown | Act::Read) && !quiet { return; }
    let fresh = matches!(i.act, Act::Create | Act::Replace | Act::Import); let changes = |p: &str| fresh || i.lines.iter().any(|l| l.path == p || l.path.starts_with(&format!("{p},")) || l.path.starts_with(&format!("{p} "))); let body = |p: &'static str| if azapi { vec!["body", "properties", p] } else { vec![p] };
    // Networks are gathered even when nothing changes, so a new one can be compared with them.
    if k == "azurerm_virtual_network" {
        let at: Vec<&str> = if azapi { vec!["body", "properties", "addressSpace", "addressPrefixes"] } else { vec!["address_space"] };
        match will(c, &at) { Will::Later if !quiet => flag(Level::Unsure, a, "Its address range isn't known until after the apply.".into()), Will::Later => {}, Will::Be(v) => for x in all(v) { let x = s(x); let Some(b) = Block::read(x) else { if !quiet && !x.contains(':') { flag(Level::Unsure, a, format!("{x} isn't an address range RuneCloud can read.")); } continue }; let touched = !quiet && (azapi || changes("address_space"));
            if touched && !rules.address_space.is_empty() && !rules.address_space.iter().filter_map(|o| Block::read(o)).any(|o| b.within(o)) { flag(Level::Stop, a, format!("{x} is outside your ranges ({}).", rules.address_space.join(", "))); }
            let own = c["before"]["id"].as_str().unwrap_or("").to_lowercase(); if touched { for (id, o) in ranges { if *id != own && Block::read(o).is_some_and(|o| o.meets(b)) { flag(Level::Stop, a, format!("{x} overlaps {o}, which {} already uses.", id.rsplit('/').next().unwrap_or(""))); } } }
            for (o, ob) in nets.iter() { if ob.meets(b) && o != a { flag(Level::Look, a, format!("{x} overlaps {o} in the same plan.")); } } nets.push((a.into(), b)); } }
    }
    if quiet { return; }
    if k == "azurerm_subnet" && !azapi && changes("address_prefixes") { match will(c, &["address_prefixes"]) { Will::Later => flag(Level::Unsure, a, "Its address range isn't known until after the apply.".into()), Will::Be(v) => for x in all(v) { if let Some(b) = Block::read(s(x)) && !rules.address_space.is_empty() && !rules.address_space.iter().filter_map(|o| Block::read(o)).any(|o| b.within(o)) { flag(Level::Stop, a, format!("{} is outside your ranges ({}).", s(x), rules.address_space.join(", "))); } } } }
    if let Some(p) = rules.names.get(&k) && (fresh || changes("name")) { match will(c, &["name"]) { Will::Later => flag(Level::Unsure, a, "Its name isn't known until after the apply.".into()), Will::Be(n) => if !p.iter().any(|p| fits(p, s(n))) { flag(Level::Look, a, format!("\"{}\" doesn't fit your naming, which is {}.", s(n), p.join(" or "))); } } }
    if !rules.regions.is_empty() && (c["after"].get("location").is_some() || c["after_unknown"].get("location").is_some()) && changes("location") { match will(c, &["location"]) { Will::Later => flag(Level::Unsure, a, "Its region isn't known until after the apply.".into()), Will::Be(v) if v.is_null() || s(v) == "global" => {}, Will::Be(v) => { let n = s(v).to_lowercase().replace(' ', ""); if !rules.regions.iter().any(|r| r.to_lowercase().replace(' ', "") == n) { flag(Level::Look, a, format!("It would be in {}, which isn't one of your regions.", s(v))); } } } }
    // Open to the internet.
    for p in ["public_network_access_enabled", "public_network_access", "allow_nested_items_to_be_public", "publicNetworkAccess", "allowBlobPublicAccess"] {
        let at = if azapi { body(p) } else { vec![p] }; if !azapi && !changes(p) { continue; } let what = if p.contains("ublic_network") || p.contains("publicN") { "It would answer to the public internet." } else { "Files in it could be made public to anyone." };
        match will(c, &at) { Will::Later => flag(Level::Unsure, a, format!("Whether it's open to the internet ({p}) isn't known until after the apply.")), Will::Be(v) => if *v == true || s(v).eq_ignore_ascii_case("enabled") { flag(Level::Look, a, what.into()) } }
    }
    if k == "azurerm_public_ip" && fresh { flag(Level::Look, a, "A new public IP address.".into()); }
    if k == "azurerm_role_assignment" && fresh { let n = if azapi { Will::Later } else { will(c, &["role_definition_name"]) }; match n { Will::Be(v) if ["owner", "contributor", "user access administrator", "role based access control administrator"].contains(&s(v).to_lowercase().as_str()) => flag(Level::Look, a, format!("It gives someone {} on {}.", s(v), c["after"]["scope"].as_str().unwrap_or("a scope that isn't known yet"))), Will::Be(v) if !v.is_null() => {}, _ => flag(Level::Unsure, a, "The plan gives a role by its ID or doesn't name it, so check which one it is.".into()) } }
    if k == "azurerm_network_security_rule" && !azapi { rule(a, "", &c["after"], &c["after_unknown"], rules, flag); }
    if k == "azurerm_network_security_group" && !azapi && changes("security_rule") { let u = &c["after_unknown"]["security_rule"]; if *u == true { flag(Level::Unsure, a, "Its rules aren't known until after the apply.".into()); } for (n, x) in all(&c["after"]["security_rule"]).into_iter().enumerate() { if all(&c["before"]["security_rule"]).contains(&x) { continue; } rule(a, s(&x["name"]), x, &u[n], rules, flag); } }
    if azapi && k.starts_with("azurerm_network_security") { flag(Level::Unsure, a, "It's written with azapi, so its inbound rules weren't checked. Read them yourself.".into()); }
    if k == "azurerm_firewall_policy_rule_collection_group" && (fresh || changes("nat_rule_collection")) && !empty(&c["after"]["nat_rule_collection"]) { flag(Level::Look, a, "It lets traffic from outside through the firewall (a NAT rule).".into()); }
}
/// One network rule. Only ones that let traffic in matter.
fn rule(a: &str, name: &str, x: &Value, u: &Value, rules: &Rules, flag: &mut impl FnMut(Level, &str, String)) {
    let it = if name.is_empty() { "This rule".to_string() } else { format!("The rule \"{name}\"") }; for f in ["direction", "access", "destination_port_range", "destination_port_ranges", "source_address_prefix", "source_address_prefixes"] { if marked(&u[f]) { return flag(Level::Unsure, a, format!("{it} isn't fully known until after the apply ({}).", f.replace('_', " "))); } }
    if *u == true { return flag(Level::Unsure, a, format!("{it} isn't known until after the apply.")); } if !s(&x["direction"]).eq_ignore_ascii_case("inbound") || !s(&x["access"]).eq_ignore_ascii_case("allow") { return; }
    let ports: Vec<&str> = all(&x["destination_port_range"]).into_iter().chain(all(&x["destination_port_ranges"])).map(s).filter(|p| !p.is_empty()).collect(); let from: Vec<&str> = all(&x["source_address_prefix"]).into_iter().chain(all(&x["source_address_prefixes"])).map(s).filter(|p| !p.is_empty()).collect();
    let bad: Vec<&str> = ports.iter().copied().filter(|p| ports_ok(p, rules.inbound_ports.as_deref().unwrap_or(&[80, 443])) != Some(true)).collect(); let world = from.iter().any(|f| ["*", "internet", "any", "0.0.0.0/0", "0.0.0.0"].contains(&f.to_lowercase().as_str())); let limit = rules.inbound_ports.as_ref().map(|v| if v.is_empty() { " No port is allowed.".to_string() } else { format!(" Only {} is allowed.", v.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")) });
    if ports.is_empty() { return flag(Level::Unsure, a, format!("{it} lets traffic in, but the plan doesn't say on which ports.")); } if bad.is_empty() { if world { flag(Level::Look, a, format!("{it} lets anyone in on port {}.", ports.join(", "))); } return; }
    // Without a house rule, what a private network may reach is its own business.
    if limit.is_none() && !world && !from.is_empty() { return; }
    let p = if bad.contains(&"*") { "every port".to_string() } else { format!("port {}", bad.join(", ")) }; flag(if world { Level::Stop } else { Level::Look }, a, format!("{it} lets {} in on {p}.{}", if world { "anyone".into() } else if from.is_empty() { "an unnamed group".into() } else { from.join(", ") }, limit.unwrap_or_default()));
}

impl Plan {
    pub fn count(&self, a: Act) -> usize { self.items.iter().filter(|i| i.act == a).count() }
    pub fn flagged(&self, l: Level) -> usize { self.flags.iter().filter(|f| f.level == l).count() }
    /// One sentence for the whole thing.
    pub fn sum(&self) -> String {
        let p: Vec<String> = [Act::Destroy, Act::Replace, Act::Forget, Act::Unknown, Act::Change, Act::Create, Act::Import, Act::Move].into_iter().filter_map(|a| { let n = self.count(a); (n > 0).then(|| format!("{n} {}", a.word().to_lowercase())) }).collect(); if p.is_empty() { if self.outputs.is_empty() { "This plan changes nothing.".into() } else { "This plan only changes outputs.".into() } } else { format!("{}.", p.join(", ")) }
    }
    /// Text for the change record. Hidden values stay hidden.
    pub fn record(&self) -> String {
        let mut o = String::new(); let list = |o: &mut String, t: &str, a: Act| { let v: Vec<&Item> = self.items.iter().filter(|i| i.act == a && !i.noise).collect(); if v.is_empty() { return; } writeln!(o, "\n{t} ({})", v.len()).ok(); for i in v { let forced: Vec<&str> = i.lines.iter().filter(|l| l.forces).map(|l| l.path.as_str()).collect(); let what = if a == Act::Change { format!(": {}", names(&i.lines)) } else if !forced.is_empty() { format!(", because of {}", forced.join("; ")) } else if !i.why.is_empty() { format!(" ({})", i.why.to_lowercase()) } else { String::new() }; writeln!(o, "- {} [{}]{what}", i.name, i.address).ok(); } };
        writeln!(o, "What this change does\n{}", self.sum()).ok(); for (t, a) in [("Destroyed", Act::Destroy), ("Replaced (destroyed, then made again)", Act::Replace), ("No longer managed", Act::Forget), ("Not understood", Act::Unknown), ("Changed in place", Act::Change), ("Created", Act::Create), ("Brought under Terraform", Act::Import), ("Renamed in the code only", Act::Move)] { list(&mut o, t, a); }
        let n = self.items.iter().filter(|i| i.noise).count(); if n > 0 { writeln!(o, "\nTags only: {n}").ok(); }
        if let Some(b) = &self.bill { write!(o, "\nCost\n{}", b.text()).ok(); }
        writeln!(o, "\nRisks").ok(); if self.flags.is_empty() { writeln!(o, "Nothing in the plan breaks the rules it was checked against ({}).", self.rules).ok(); } for f in &self.flags { writeln!(o, "- {}: {}{}", f.level.word(), if f.address.is_empty() { String::new() } else { format!("{}. ", f.address) }, f.text).ok(); }
        writeln!(o, "\nTo undo it").ok(); if self.count(Act::Create) + self.count(Act::Change) + self.count(Act::Import) + self.count(Act::Move) > 0 { writeln!(o, "- Revert the commit, plan again, and check the new plan only takes back what's listed here.").ok(); } if self.count(Act::Destroy) + self.count(Act::Replace) > 0 { writeln!(o, "- Reverting makes the destroyed things again, but empty. Confirm a backup or restore path for each before applying.").ok(); } if self.count(Act::Forget) > 0 { writeln!(o, "- Bring back anything let go with terraform import.").ok(); }
        writeln!(o, "- Apply the saved plan file itself, so nothing else can slip in between review and apply.").ok();
        writeln!(o, "\nPlan: {}, Terraform {}{}", if self.file.is_empty() { "unnamed" } else { &self.file }, if self.version.is_empty() { "unknown" } else { &self.version }, if self.at.is_empty() { String::new() } else { format!(", made {}", self.at) }).ok(); o
    }
}
