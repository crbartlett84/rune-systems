//! What Terraform looks after, held against what's in Azure: changed by hand, gone, or never in Terraform at all.
use crate::{answer::{Answer, How, Ledger, Read, Spot, Trouble}, azure::Az, inventory::{Change, Inventory, Thing, kind_word, top}, repos::{Backend, Block, Git, Pull, Repo, Run, coded, scan, wanted}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashMap, HashSet}, path::PathBuf, sync::Mutex, thread};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Found { pub repo: Repo, pub branch: String, pub pulls: Vec<Pull>, pub runs: Vec<Run>, pub blocks: Vec<Block>, pub backends: Vec<Backend> }
/// Something Terraform looks after. Of everything in a state file, only this is kept.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Managed { pub address: String, pub id: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct StateFile { pub from: String, pub items: Vec<Managed> }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Code { pub at: i64, pub repos: Vec<Found>, pub states: Vec<StateFile>, pub reads: Vec<Read> }
/// Where else to look for state: a storage account, one container in it, or a file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)] pub enum Store { Blobs { account: String, container: String }, File(PathBuf) }
impl Store {
    pub fn parse(s: &str) -> Option<Self> { let s = s.trim().trim_start_matches("https://"); let mut p = s.split('/'); let a = p.next()?.trim_end_matches(".blob.core.windows.net").to_lowercase(); let c = p.next().unwrap_or("").to_lowercase(); (Az::account(&a) && c.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '$')).then_some(Store::Blobs { account: a, container: c }) }
    pub fn name(&self) -> String { match self { Store::Blobs { account, container } if container.is_empty() => account.clone(), Store::Blobs { account, container } => format!("{account}/{container}"), Store::File(p) => p.file_name().unwrap_or_default().to_string_lossy().into() } }
}

/// Reads what a state file looks after. Everything else in it, secrets included, is dropped here.
pub fn state(s: &str) -> Result<Vec<Managed>, String> {
    let v: Value = serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|_| "It isn't a Terraform state file.".to_string())?; if v["encrypted_data"].is_string() { return Err("OpenTofu has encrypted it, so RuneCloud can't read it.".into()); } if v["version"].as_u64() != Some(4) { return Err(if v["version"].is_u64() { "It's from a version of Terraform RuneCloud can't read.".into() } else { "It isn't a Terraform state file.".into() }); }
    let mut o = vec![]; for r in v["resources"].as_array().ok_or("It has no list of resources in it.")? { if r["mode"] != "managed" { continue; } let (m, k, n) = (r["module"].as_str(), r["type"].as_str().unwrap_or(""), r["name"].as_str().unwrap_or("")); for i in r["instances"].as_array().into_iter().flatten() { let at = match &i["index_key"] { Value::Null => String::new(), k => format!("[{k}]") }; o.push(Managed { address: format!("{}{k}.{n}{at}", m.map_or(String::new(), |m| format!("{m}."))), id: i["attributes"]["id"].as_str().unwrap_or("").to_lowercase() }); } } Ok(o)
}
const ROLE: &str = "The Storage Blob Data Reader role on it. Or choose a copy of the state file, made with: terraform state pull > state.json";

pub fn gather(git: &Git, z: &Az, repos: &[Repo], stores: &[Store], say: impl Fn(String) + Sync) -> Code {
    let mut l = Ledger::default(); let mut c = Code { at: jiff::Timestamp::now().as_second(), ..Default::default() }; let mut from: Vec<(String, String)> = vec![]; let n = repos.len();
    for (i, r) in repos.iter().enumerate() {
        say(format!("Reading {}, {} of {n}", r.full(), i + 1)); let spot = |w: &str, fix: &str| Spot::new(w, &r.full(), &r.url()).fix(fix); let see = if r.devops() { "Basic access in the organization, and Read on the repo." } else { "Read access to the repo." }; l.owe(["Repo", "Code", "Pull requests", "Pipelines"].map(|w| spot(w, see)));
        let Some(branch) = l.open(spot("Repo", see), git.branch(r)).into_iter().next() else { for w in ["Code", "Pull requests", "Pipelines"] { let how = l.how("Repo", &r.url()).unwrap_or(How::Failed); l.note(spot(w, see), Trouble::new(how, "The repo itself couldn't be opened, so this wasn't asked.")); } continue };
        let mut f = Found { repo: r.clone(), branch: branch.clone(), pulls: l.open(spot("Pull requests", see), git.pulls(r)), runs: l.open(spot("Pipelines", if r.devops() { "Read on its pipelines." } else { "Read access to Actions on the repo." }), git.runs(r)), ..Default::default() };
        for p in &mut f.pulls { p.check = f.runs.iter().find(|x| x.pull == p.n || !p.sha.is_empty() && x.sha == p.sha).map(|x| x.state); }
        let all: Vec<_> = l.open(spot("Code", see), git.files(r, &branch)).into_iter().filter(|x| wanted(&x.0)).collect(); let many = all.len(); let next = Mutex::new(all.iter().take(1500)); let got = Mutex::new((vec![], vec![]));
        thread::scope(|s| for _ in 0..6 { s.spawn(|| while let Some((p, k)) = { let x = next.lock().unwrap().next(); x } { let r = git.text(r, &branch, k); let mut g = got.lock().unwrap(); match r { Ok(t) => g.0.push(scan(p, &t)), Err(e) => g.1.push((p.clone(), e)) } }); }); let (good, bad) = got.into_inner().unwrap();
        for (b, k) in good { f.blocks.extend(b); f.backends.extend(k); } f.blocks.sort_by(|a, b| (&a.file, a.line).cmp(&(&b.file, b.line))); if let Some((p, e)) = bad.first() { l.note(spot("Code", see), Trouble::new(How::Partial, format!("{} of its {many} files couldn't be read, {p} among them. {}", bad.len(), e.why))); } else if many > 1500 { l.note(spot("Code", see), Trouble::new(How::Partial, format!("It has {many} Terraform and pipeline files. Only 1,500 were read."))); }
        let whole = |b: &&Backend| b.kind == "azurerm" && Az::account(&b.account); for b in f.backends.iter().filter(whole) { let x = (b.account.clone(), b.container.clone()); if !from.contains(&x) { from.push(x); } }
        // Terraform with no word on where its state is means nothing can be said about drift.
        if let Some(b) = f.backends.iter().find(|b| b.kind != "azurerm") { l.note(spot("Terraform state", "Choose a copy of the state file, made with: terraform state pull > state.json"), Trouble::new(How::Blocked, format!("{} keeps its state in \"{}\", which RuneCloud can't read.", b.file, b.kind))); } else if f.blocks.iter().any(|b| b.kind.starts_with("azurerm_") || b.kind.starts_with("azapi_")) && !f.backends.iter().any(|b| whole(&b)) && stores.is_empty() { l.note(spot("Terraform state", "Add the storage account that holds it, or choose a copy of the state file."), Trouble::new(How::Hidden, "There's Terraform for Azure here, but the code doesn't say where its state is kept.")); } c.repos.push(f);
    }
    let mut files = vec![]; for s in stores { match s { Store::Blobs { account, container } => { let x = (account.clone(), container.clone()); if !from.contains(&x) { from.push(x); } } Store::File(p) => files.push(p) } } let whole: HashSet<String> = from.iter().filter(|x| x.1.is_empty()).map(|x| x.0.clone()).collect(); from.retain(|x| x.1.is_empty() || !whole.contains(&x.0)); let mut keep = |l: &mut Ledger, at: Spot, a: Result<String, Trouble>| match a.and_then(|t| state(&t).map_err(|e| Trouble::new(How::Failed, e))) { Ok(i) => { let name = at.name.clone(); let i = l.open(at, Answer::got(i)); c.states.push(StateFile { from: name, items: i }); } Err(e) => l.note(at, e) };
    for p in files { let name = p.file_name().unwrap_or_default().to_string_lossy().to_string(); keep(&mut l, Spot::new("Terraform state", &name, &p.display().to_string()).fix("Choose the file again, or take it off the list."), std::fs::read_to_string(p).map_err(|e| Trouble::new(How::Failed, format!("The file couldn't be read: {e}")))); }
    for (a, k) in from {
        say(format!("Reading Terraform's state in {a}")); let boxes = if k.is_empty() { l.open(Spot::new("Containers", &a, &a).fix(ROLE), z.blobs(&a, "/?comp=list", "Container")) } else { vec![k] };
        for k in boxes { let likely = k.contains("state") || k.contains("terraform"); let at = Spot::new("Terraform state", &format!("{a}/{k}"), &format!("{a}/{k}")).fix(ROLE); let names: Vec<String> = l.open(at.clone(), z.blobs(&a, &format!("/{}?restype=container&comp=list", coded(&k)), "Blob")).into_iter().filter(|n| n.contains("tfstate") || likely && !n.contains('.')).collect(); if names.is_empty() && likely && !l.bad("Terraform state", &format!("{a}/{k}")) { l.note(at, Trouble::new(How::Hidden, "There's no state file in it.")); }
            for n in names { let full = format!("{a}/{k}/{n}"); keep(&mut l, Spot::new("Terraform state", &full, &full).fix(ROLE), z.blob(&a, &format!("/{}/{}", coded(&k), coded(&n).replace("%2F", "/")))); } }
    }
    c.reads = l.close(); c
}

/// Changed by a person, on something Terraform looks after, and not put back since.
#[derive(Debug, Clone, Default, PartialEq)] pub struct Hand { pub id: String, pub name: String, pub address: String, pub who: String, pub with: String, pub at: i64, pub props: Vec<(String, String, String)> }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Gone { pub id: String, pub address: String, /** Who deleted it, if Azure still knows. */ pub who: Option<(String, i64)> }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Loose { pub id: String, pub real: String, pub name: String, pub kind: String, pub group: String, pub sub: String, pub made: Option<(String, i64)>, pub tf: Option<&'static str> }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Drift { pub hand: Vec<Hand>, pub gone: Vec<Gone>, pub loose: Vec<Loose>, /** The same, in subscriptions Terraform has nothing in. */ pub elsewhere: Vec<Loose>, /** How many things Terraform looks after. */ pub managed: usize, /** Of those, how many couldn't be looked for. */ pub unsure: usize, /** Changed, and Azure doesn't say by whom. */ pub nameless: usize }

/// Whether someone did this themselves, rather than a pipeline or Azure.
pub fn person(c: &Change) -> bool { (c.by_type == "User" || c.by_type.is_empty() && c.by.contains('@')) && !c.with.to_lowercase().contains("terraform") }
/// Settings Azure moves by itself.
fn quiet(p: &str) -> bool { let l = p.to_lowercase(); ["provisioningstate", "etag", "systemdata", "properties.extended", "lastmodified", "changedtime", "createdtime", "timecreated", "instanceview", "tags.hidden-", "resourceguid", "uniqueid", "currentserviceobjective", "maxlogsize"].iter().any(|w| l.contains(w)) }
/// Things Azure or something else in the inventory made for itself.
fn made_by_azure(x: &Thing, v: &Inventory) -> bool {
    if !x.by.is_empty() || !x.props["privateEndpoint"]["id"].is_null() || x.props["managedBy"].is_string() { return true; } if ["microsoft.network/networkwatchers", "microsoft.alertsmanagement/smartdetectoralertrules", "microsoft.compute/virtualmachines/extensions", "microsoft.compute/restorepointcollections", "microsoft.security/automations"].contains(&x.kind.as_str()) || x.kind == "microsoft.sql/servers/databases" && x.name.ends_with("master") { return true; }
    let g = x.group.to_lowercase(); if ["networkwatcherrg", "defaultresourcegroup-", "azurebackuprg_", "cloud-shell-storage-"].iter().any(|w| g.starts_with(w)) { return true; } v.groups.iter().any(|r| r.sub == x.sub && !r.by.is_empty() && r.name.eq_ignore_ascii_case(&x.group))
}
/// The azurerm name for a kind of thing.
pub fn tf_kind(x: &Thing) -> Option<&'static str> {
    let linux = x.props["storageProfile"]["osDisk"]["osType"].as_str().or(x.props["reserved"].as_bool().map(|r| if r { "Linux" } else { "Windows" })) == Some("Linux");
    Some(match x.kind.as_str() { "microsoft.compute/virtualmachines" => if linux { "azurerm_linux_virtual_machine" } else { "azurerm_windows_virtual_machine" }, k => [("microsoft.resources/subscriptions/resourcegroups", "azurerm_resource_group"), ("microsoft.network/virtualnetworks", "azurerm_virtual_network"), ("microsoft.network/networksecuritygroups", "azurerm_network_security_group"), ("microsoft.network/networkinterfaces", "azurerm_network_interface"), ("microsoft.network/publicipaddresses", "azurerm_public_ip"), ("microsoft.network/privateendpoints", "azurerm_private_endpoint"), ("microsoft.network/routetables", "azurerm_route_table"), ("microsoft.network/azurefirewalls", "azurerm_firewall"), ("microsoft.network/firewallpolicies", "azurerm_firewall_policy"), ("microsoft.network/virtualhubs", "azurerm_virtual_hub"), ("microsoft.network/virtualwans", "azurerm_virtual_wan"), ("microsoft.network/natgateways", "azurerm_nat_gateway"), ("microsoft.network/loadbalancers", "azurerm_lb"), ("microsoft.network/applicationgateways", "azurerm_application_gateway"), ("microsoft.network/bastionhosts", "azurerm_bastion_host"), ("microsoft.network/virtualnetworkgateways", "azurerm_virtual_network_gateway"), ("microsoft.network/privatednszones", "azurerm_private_dns_zone"), ("microsoft.network/dnszones", "azurerm_dns_zone"), ("microsoft.keyvault/vaults", "azurerm_key_vault"), ("microsoft.storage/storageaccounts", "azurerm_storage_account"), ("microsoft.compute/disks", "azurerm_managed_disk"), ("microsoft.compute/snapshots", "azurerm_snapshot"), ("microsoft.compute/availabilitysets", "azurerm_availability_set"), ("microsoft.sql/servers", "azurerm_mssql_server"), ("microsoft.sql/servers/databases", "azurerm_mssql_database"), ("microsoft.web/serverfarms", "azurerm_service_plan"), ("microsoft.operationalinsights/workspaces", "azurerm_log_analytics_workspace"), ("microsoft.insights/components", "azurerm_application_insights"), ("microsoft.managedidentity/userassignedidentities", "azurerm_user_assigned_identity"), ("microsoft.recoveryservices/vaults", "azurerm_recovery_services_vault"), ("microsoft.cognitiveservices/accounts", "azurerm_cognitive_account"), ("microsoft.containerregistry/registries", "azurerm_container_registry"), ("microsoft.containerservice/managedclusters", "azurerm_kubernetes_cluster"), ("microsoft.documentdb/databaseaccounts", "azurerm_cosmosdb_account")].iter().find(|m| m.0 == k)?.1 })
}
impl Code {
    pub fn gaps(&self) -> impl Iterator<Item = &Read> { self.reads.iter().filter(|r| r.how.is_some()) }
    /// Places state should have come from and didn't, so "not in Terraform" can't be trusted.
    pub fn unread(&self) -> usize { self.gaps().filter(|g| ["Terraform state", "Containers"].contains(&g.what.as_str())).count() }
    /// Where something in Terraform is written down: the repo, and the line in it.
    pub fn places(&self, address: &str) -> Vec<(&Found, &Block)> { let a = strip(address); let mut p = a.rsplit('.'); let (Some(n), Some(k)) = (p.next(), p.next()) else { return vec![] }; self.repos.iter().flat_map(|f| f.blocks.iter().filter(|b| b.kind == k && b.name == n).map(move |b| (f, b))).collect() }
    pub fn compare(&self, v: &Inventory) -> Drift {
        let mut d = Drift::default(); let mut ours: HashMap<&str, &str> = HashMap::new(); for m in self.states.iter().flat_map(|s| &s.items) { if m.id.starts_with("/subscriptions/") { ours.entry(&m.id).or_insert(&m.address); } } d.managed = ours.len(); if self.states.is_empty() { return d; }
        // A child in Terraform, like a subnet, means changes to its parent matter too.
        let mut tops: HashMap<String, &str> = HashMap::new(); for (id, a) in &ours { if let Some((_, g, one)) = top(id) { let k = one.or(g).unwrap_or_default(); if k == **id { tops.insert(k, a); } else { tops.entry(k).or_insert(a); } } }
        let mut by: BTreeMap<&str, Vec<&Change>> = BTreeMap::new(); for c in &v.changes { if tops.contains_key(&c.target) { by.entry(&c.target).or_default().push(c); } }
        let deleted: HashMap<&str, &Change> = v.changes.iter().filter(|c| c.kind == "Delete").rev().map(|c| (c.target.as_str(), c)).collect(); let have: HashSet<&str> = v.things.iter().chain(&v.groups).map(|x| x.id.as_str()).collect();
        for (id, mut c) in by {
            if !have.contains(id) { continue; } c.sort_by_key(|c| c.at); let mut p: BTreeMap<&str, (&str, &str, bool)> = BTreeMap::new(); let mut last: Option<&Change> = None; let mut dark = false;
            for c in c.iter().filter(|c| c.kind == "Update") { let who = person(c); let mut real = false; for (k, a, b) in &c.props { if quiet(k) { continue; } real = true; let e = p.entry(k).or_insert((a, b, who)); if !e.2 { e.0 = a; } e.1 = b; e.2 = who; } if real && who { last = Some(c); } dark |= real && !who && ["", "Unspecified", "System"].contains(&c.by_type.as_str()); }
            let props: Vec<_> = p.into_iter().filter(|(_, x)| x.2 && x.0 != x.1).map(|(k, x)| (k.to_string(), x.0.to_string(), x.1.to_string())).collect(); if let (Some(c), false) = (last, props.is_empty()) { d.hand.push(Hand { id: id.into(), name: name(v, id), address: tops[id].into(), who: c.by.clone(), with: c.with.clone(), at: c.at, props }); } else if dark { d.nameless += 1; }
        }
        let seen: HashSet<&str> = v.subs.iter().map(|s| s.id.as_str()).collect(); let shaky: HashSet<&str> = v.gaps().filter(|g| g.what == "Resources" || g.what == "Resource groups").map(|g| g.sub.as_str()).collect(); let kinds: HashSet<&str> = v.things.iter().map(|x| x.kind.as_str()).collect();
        for (id, a) in &ours {
            let Some((s, g, one)) = top(id) else { continue }; if have.contains(id) { continue; } let own = one.as_deref() == Some(id) || one.is_none() && g.as_deref() == Some(id); let known = one.is_none() || { let p: Vec<&str> = id.split('/').collect(); p.len() > 7 && kinds.contains(format!("{}/{}", p[6], p[7]).as_str()) }; let del = deleted.get(id);
            // Only something Azure would have listed can be called gone. The rest is said to be unchecked.
            if !own && !(one.as_deref().is_some_and(|o| !have.contains(o)) && del.is_some()) || !seen.contains(s.as_str()) || shaky.contains(s.as_str()) || shaky.contains("") || !known && del.is_none() { d.unsure += 1; continue; } d.gone.push(Gone { id: id.to_string(), address: a.to_string(), who: del.map(|c| (c.by.clone(), c.at)) });
        }
        let subs: HashSet<String> = ours.keys().filter_map(|i| top(i).map(|x| x.0)).collect(); let made: HashMap<&str, &Change> = v.changes.iter().filter(|c| c.kind == "Create").map(|c| (c.target.as_str(), c)).collect();
        for x in v.groups.iter().chain(&v.things) { if ours.contains_key(x.id.as_str()) || made_by_azure(x, v) || x.kind.ends_with("resourcegroups") && (!x.by.is_empty() || ["networkwatcherrg", "defaultresourcegroup-", "cloud-shell-storage-", "azurebackuprg_"].iter().any(|w| x.name.to_lowercase().starts_with(w))) { continue; }
            let o = Loose { id: x.id.clone(), real: if x.real.is_empty() { x.id.clone() } else { x.real.clone() }, name: x.name.clone(), kind: if x.kind.ends_with("resourcegroups") { "Resource group".into() } else { kind_word(&x.kind) }, group: if x.kind.ends_with("resourcegroups") { x.name.clone() } else { x.group.clone() }, sub: x.sub.clone(), made: made.get(x.id.as_str()).map(|c| (c.by.clone(), c.at)), tf: tf_kind(x) }; if subs.contains(&x.sub) { d.loose.push(o) } else { d.elsewhere.push(o) } }
        d.hand.sort_by_key(|h| std::cmp::Reverse(h.at)); d.gone.sort_by(|a, b| a.address.cmp(&b.address)); for l in [&mut d.loose, &mut d.elsewhere] { l.sort_by(|a, b| (&a.sub, a.group.to_lowercase(), a.kind != "Resource group", &a.kind, &a.name).cmp(&(&b.sub, b.group.to_lowercase(), b.kind != "Resource group", &b.kind, &b.name))); } d
    }
}
fn strip(a: &str) -> String { let mut o = String::new(); let mut n = 0; for c in a.chars() { match c { '[' => n += 1, ']' => n -= 1, c if n == 0 => o.push(c), _ => {} } } o }
fn name(v: &Inventory, id: &str) -> String { v.things.iter().chain(&v.groups).find(|x| x.id == id).map_or_else(|| id.rsplit('/').next().unwrap_or("").into(), |x| x.name.clone()) }
/// Import blocks, so Terraform can take these over without making them again.
pub fn imports(l: &[&Loose]) -> String {
    let mut o = String::from("# Made by RuneCloud. Write the code for these with:\n#   terraform plan -generate-config-out=imported.tf\n# Then read that plan. It should import, and change nothing.\n"); let mut used = HashSet::new(); let mut skipped = vec![];
    for x in l { let Some(k) = x.tf else { skipped.push(x); continue }; let mut n: String = x.name.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect(); if !n.starts_with(|c: char| c.is_ascii_alphabetic()) { n.insert_str(0, "r_"); } let base = n.clone(); let mut i = 2; while !used.insert(format!("{k}.{n}")) { n = format!("{base}_{i}"); i += 1; } o += &format!("\nimport {{\n  to = {k}.{n}\n  id = \"{}\"\n}}\n", x.real.replace('\\', "\\\\").replace('"', "\\\"").replace("${", "$${")); }
    if !skipped.is_empty() { o += "\n# RuneCloud doesn't know what Terraform calls these:\n"; for x in skipped { o += &format!("#   {} ({})\n", x.real, x.kind); } } o
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn states() {
        let s = r#"{"version":4,"terraform_version":"1.17.3","outputs":{"p":{"value":"hunter2"}},"resources":[{"mode":"data","type":"a","name":"b","instances":[{}]},{"module":"module.x[\"a.b\"]","mode":"managed","type":"azurerm_key_vault","name":"kv","instances":[{"index_key":"one","attributes":{"id":"/subscriptions/X","secret":"hunter2"}},{"index_key":0,"attributes":{"id":"/Y"}}]}]}"#; let m = state(s).unwrap(); assert_eq!(m.iter().map(|m| (m.address.as_str(), m.id.as_str())).collect::<Vec<_>>(), [("module.x[\"a.b\"].azurerm_key_vault.kv[\"one\"]", "/subscriptions/x"), ("module.x[\"a.b\"].azurerm_key_vault.kv[0]", "/y")]); assert!(!format!("{m:?}").contains("hunter2"));
        assert!(state(r#"{"serial":1,"encrypted_data":"x"}"#).unwrap_err().contains("encrypted")); assert!(state("{}").is_err() && state("nope").is_err() && state(r#"{"version":3}"#).unwrap_err().contains("version"));
        let c = Code { repos: vec![Found { blocks: vec![Block { kind: "azurerm_key_vault".into(), name: "kv".into(), file: "m/x.tf".into(), line: 4 }], ..Default::default() }], ..Default::default() }; for a in ["module.x[\"a.b\"].azurerm_key_vault.kv[\"o.n\"]", "azurerm_key_vault.kv", "azurerm_key_vault.kv[0]"] { assert_eq!(c.places(a).len(), 1, "{a}"); } assert!(c.places("azurerm_key_vault.other").is_empty() && c.places("").is_empty());
    }
    #[test] fn stores() { assert_eq!(Store::parse("https://satfstate001.blob.core.windows.net/tfstate/x.tfstate").unwrap().name(), "satfstate001/tfstate"); assert_eq!(Store::parse("satfstate001").unwrap().name(), "satfstate001"); for s in ["", "a.b.c", "evil.example/x", "sa tf", "x@y/z"] { assert!(Store::parse(s).is_none(), "{s}"); } }
    #[test] fn import_blocks() { let x = |n: &str, tf| Loose { name: n.into(), real: format!("/subscriptions/S/resourceGroups/rg/providers/P/{n}"), kind: "K".into(), tf, ..Default::default() }; let (a, b, c) = (x("kv-1", Some("azurerm_key_vault")), x("KV_1", Some("azurerm_key_vault")), x("odd", None)); let t = imports(&[&a, &b, &c]); assert!(t.contains("to = azurerm_key_vault.kv_1\n") && t.contains("to = azurerm_key_vault.kv_1_2\n") && t.contains("resourceGroups/rg/providers/P/kv-1\"") && t.contains("#   /subscriptions/S/resourceGroups/rg/providers/P/odd (K)")); }
}
