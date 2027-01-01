//! Everything one sign-in can see in Azure, and everything it can't.
use crate::{answer::{Answer, How, Ledger, Read, Spot, Trouble}, azure::{Az, Who}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{collections::{BTreeMap, HashMap, HashSet}, sync::{Mutex, mpsc}, thread};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Sub { pub id: String, pub name: String, pub state: String, /** Its management groups, from the top. */ pub path: Vec<String>, /** Azure's name for how it's paid for. */ #[serde(default)] pub offer: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Thing { pub id: String, pub name: String, pub kind: String, pub place: String, pub group: String, pub sub: String, pub tags: BTreeMap<String, String>, pub props: Value, /** Its ID as Azure writes it. Terraform minds the capitals. */ #[serde(default)] pub real: String, /** What it was made for, if something else looks after it. */ #[serde(default)] pub by: String, #[serde(default)] pub sku: String, /** Bought from the Marketplace, with a plan of its own. */ #[serde(default)] pub plan: bool, /** The zones it's in, if it was put in one. */ #[serde(default)] pub zones: Vec<String>, /** What it's sold as, next to its size. */ #[serde(default)] pub tier: String }
/// Something with an end date.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Ends { pub what: String, pub name: String, pub on: String, pub sub: String, /** Seconds, or none if it never ends. */ pub at: Option<i64>, pub off: bool }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Change { pub id: String, pub at: i64, pub by: String, /** User, Application, System or Unspecified. */ #[serde(default)] pub by_type: String, pub with: String, pub kind: String, pub target: String, pub props: Vec<(String, String, String)> }
/// A role that could be switched on in PIM.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Role { pub name: String, pub scope: String, pub scope_name: String, pub on: bool, pub ends: Option<i64> }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)]
pub struct Inventory { pub comply: crate::comply::Comply, /** Policies in force, and names in private zones. */ pub ground: crate::foundation::Ground, pub costs: crate::costs::Costs, pub code: crate::drift::Code, pub health: crate::watch::Health, pub at: i64, pub who: String, pub tenant: String, pub tenant_name: String, pub subs: Vec<Sub>, pub groups: Vec<Thing>, pub things: Vec<Thing>, pub ends: Vec<Ends>, pub changes: Vec<Change>, pub roles: Vec<Role>, pub reads: Vec<Read>, /** What Azure Backup looks after. */ pub kept: Vec<crate::moves::Kept>, /** Machines that Site Recovery copies to another region. */ pub copies: Vec<crate::recover::Copy>, /** The move being worked out. */ pub moving: crate::moves::Moving, /** Who has access, once it's been read. */ pub access: crate::access::Access, /** What Defender and Advisor found. */ pub safety: crate::safety::Safety, /** How busy machines were. */ pub fit: crate::fit::Fits, /** Regions that have zones. */ pub zoned: Vec<String> }

fn t(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
fn when(v: &Value) -> Option<i64> { v.as_i64().or_else(|| v.as_str()?.parse::<jiff::Timestamp>().ok().map(|t| t.as_second())) }
/// The short name of a kind of thing: microsoft.keyvault/vaults is "vaults" in the "keyvault" family.
pub fn kind_word(k: &str) -> String {
    let known = [("microsoft.keyvault/vaults", "Key vault"), ("microsoft.network/virtualnetworks", "Virtual network"), ("microsoft.network/networksecuritygroups", "Network security group"), ("microsoft.network/privateendpoints", "Private endpoint"), ("microsoft.network/publicipaddresses", "Public IP address"), ("microsoft.network/networkinterfaces", "Network interface"), ("microsoft.network/routetables", "Route table"), ("microsoft.network/virtualhubs", "Virtual hub"), ("microsoft.network/virtualwans", "Virtual WAN"), ("microsoft.network/azurefirewalls", "Firewall"), ("microsoft.network/firewallpolicies", "Firewall policy"), ("paloaltonetworks.cloudngfw/firewalls", "Cloud NGFW"), ("paloaltonetworks.cloudngfw/localrulestacks", "Cloud NGFW rulestack"), ("microsoft.network/privatednszones", "Private DNS zone"), ("microsoft.network/privatednszones/virtualnetworklinks", "Private DNS zone link"), ("microsoft.storage/storageaccounts", "Storage account"), ("microsoft.compute/virtualmachines", "Virtual machine"), ("microsoft.compute/disks", "Disk"), ("microsoft.sql/servers", "SQL server"), ("microsoft.sql/servers/databases", "SQL database"), ("microsoft.web/sites", "App or function"), ("microsoft.web/serverfarms", "App service plan"), ("microsoft.operationalinsights/workspaces", "Log Analytics workspace"), ("microsoft.managedidentity/userassignedidentities", "Managed identity"), ("microsoft.recoveryservices/vaults", "Recovery vault"), ("microsoft.cognitiveservices/accounts", "AI service"), ("microsoft.insights/components", "Application Insights"), ("microsoft.compute/snapshots", "Snapshot"), ("microsoft.network/natgateways", "NAT gateway"), ("microsoft.network/loadbalancers", "Load balancer")];
    let k = k.to_lowercase(); if let Some((_, w)) = known.iter().find(|x| x.0 == k) { return (*w).into(); } let mut p = k.trim_start_matches("microsoft.").splitn(2, '/'); let (a, b) = (p.next().unwrap_or(""), p.next().unwrap_or("")); if b.is_empty() { a.into() } else { format!("{b} ({a})") }
}
/// `/subscriptions/x/resourceGroups/y/providers/ns/type/name[/child/name]` cut back to the thing itself.
pub fn top(id: &str) -> Option<(String, Option<String>, Option<String>)> {
    let l = id.to_lowercase(); let p: Vec<&str> = l.trim_matches('/').split('/').collect(); if p.len() < 2 || p[0] != "subscriptions" || p[1].len() != 36 || !p[1].chars().all(|c| c.is_ascii_hexdigit() || c == '-') { return None; }
    let rg = (p.len() >= 4 && p[2] == "resourcegroups").then(|| format!("/{}", p[..4].join("/"))); let one = (rg.is_some() && p.len() >= 8 && p[4] == "providers").then(|| format!("/{}", p[..8].join("/"))); Some((p[1].into(), rg, one))
}
pub(crate) fn mentions(v: &Value, f: &mut impl FnMut(&str)) { match v { Value::String(s) if s.len() > 50 && s.get(..15).is_some_and(|x| x.eq_ignore_ascii_case("/subscriptions/")) && !s.contains(char::is_whitespace) => f(s), Value::Array(a) => a.iter().for_each(|x| mentions(x, f)), Value::Object(o) => o.values().for_each(|x| mentions(x, f)), _ => {} } }

const SEARCH: &str = "resources | project id, name, type, location, resourceGroup, subscriptionId, tags, properties, managedBy, sku, plan, zones | order by id asc";
const GROUPS: &str = "resourcecontainers | where type =~ 'microsoft.resources/subscriptions/resourcegroups' | project id, name, type, location, subscriptionId, tags, properties, managedBy | order by id asc";
const CHANGES: &str = "resourcechanges | project id, properties | order by id asc";
const READER: &str = "The Reader role there, or on a management group above it.";

/// Reads everything. `say` hears what's being read now.
pub fn gather(z: &Az, me: &Who, say: impl Fn(String) + Sync) -> Inventory {
    // What doesn't need the list of resources is asked at the same time as it. Each answer is still opened below, in its own place.
    thread::scope(|s| {
        let pim = ["roleEligibilityScheduleInstances", "roleAssignmentScheduleInstances"].map(|path| s.spawn(move || z.arm(&format!("/providers/Microsoft.Authorization/{path}?api-version=2020-10-01&$filter=asTarget()"))));
        let apps = ["applications", "servicePrincipals"].map(|path| s.spawn(move || z.graph(&format!("/v1.0/{path}?$select=id,displayName,passwordCredentials,keyCredentials&$top=999"))));
        let [groups, things, kept, copies, changes] = [GROUPS, SEARCH, crate::moves::KEPT, crate::recover::COPIES, CHANGES].map(|q| s.spawn(move || z.search(q)));
        let ground = s.spawn(move || crate::foundation::gather(z, |_| {})); gather_with(z, me, &say, Early { ground, pim, apps, groups, things, kept, copies, changes })
    })
}
type Asked<'s> = thread::ScopedJoinHandle<'s, Answer<Value>>;
struct Early<'s> { ground: thread::ScopedJoinHandle<'s, crate::foundation::Ground>, pim: [Asked<'s>; 2], apps: [Asked<'s>; 2], groups: Asked<'s>, things: Asked<'s>, kept: Asked<'s>, copies: Asked<'s>, changes: Asked<'s> }
fn got(a: Asked) -> Answer<Value> { a.join().unwrap_or_else(|_| Answer::no(Trouble::new(How::Failed, "RuneCloud tripped over the answer."))) }
/// Asks about each thing, six at a time. The answers come back in the order of the things.
fn each<B: Send>(l: &[&Thing], say: &(impl Fn(usize) + Sync), f: impl Fn(&Thing) -> B + Sync) -> Vec<B> { crate::access::many(l, &Default::default(), say, |x| f(x)).into_iter().flatten().collect() }
fn at(x: &Thing) -> &str { if x.real.is_empty() { &x.id } else { &x.real } }
fn gather_with(z: &Az, me: &Who, say: &(impl Fn(String) + Sync), early: Early) -> Inventory {
    let mut l = Ledger::default(); let mut v = Inventory { at: jiff::Timestamp::now().as_second(), who: me.name.clone(), tenant: me.tenant.clone(), tenant_name: me.tenant_name.clone(), ..Default::default() }; let spot = |w: &str, n: &str, id: &str| Spot::new(w, n, id);
    say("Finding your subscriptions".into());
    v.subs = l.open(spot("Subscriptions", "Your subscriptions", "subscriptions").fix(READER), z.arm("/subscriptions?api-version=2022-12-01")).iter().map(|s| Sub { id: t(&s["subscriptionId"]).to_lowercase(), name: t(&s["displayName"]), state: t(&s["state"]), path: vec![], offer: t(&s["subscriptionPolicies"]["quotaId"]) }).collect();
    if v.subs.is_empty() && v.reads.is_empty() { l.note(spot("Access", "This sign-in", "nothing"), Trouble::new(How::Hidden, "This sign-in can't see a single subscription. If your access comes from PIM, switch the role on first.")); }
    for e in l.open(spot("Management groups", "Management groups", "entities").fix("The Management Group Reader role at the top."), z.arm_ask("/providers/Microsoft.Management/getEntities?api-version=2020-05-01")) {
        let (id, p) = (t(&e["name"]).to_lowercase(), &e["properties"]); let is_sub = t(&e["type"]).to_lowercase().contains("subscriptions"); let name = if t(&p["displayName"]).is_empty() { id.clone() } else { t(&p["displayName"]) };
        if let Some(s) = v.subs.iter_mut().find(|s| s.id == id) { s.path = p["parentDisplayNameChain"].as_array().map_or(vec![], |a| a.iter().map(t).collect()); }
        else if is_sub { l.note(spot("Subscription", &name, &format!("/subscriptions/{id}")).fix(READER), Trouble::new(How::Hidden, "Your management groups list this subscription, but you can't look inside it.")); }
        else if p["permissions"] == "noaccess" { l.note(spot("Management group", &name, &t(&e["id"])).fix("The Management Group Reader role on it."), Trouble::new(How::Denied, "It's there, but you can't look inside it. It may hold subscriptions that aren't listed here.")); }
    }
    // Roles waiting in PIM explain a lot of what's missing.
    let [a, b] = early.pim; for (on, path, a) in [(false, "roleEligibilityScheduleInstances", a), (true, "roleAssignmentScheduleInstances", b)] {
        let name = if on { "Roles you have on now" } else { "Roles waiting in PIM" };
        v.roles.extend(l.open(spot("Roles", name, path), got(a).map(|r| Some(r["properties"].clone()))).iter().map(|p| { let e = &p["expandedProperties"]; Role { name: t(&e["roleDefinition"]["displayName"]), scope: t(&p["scope"]).to_lowercase(), scope_name: t(&e["scope"]["displayName"]), on, ends: when(&p["endDateTime"]) } }));
    }
    say("Listing what's in them".into());
    let thing = |r: Value| Thing { id: t(&r["id"]).to_lowercase(), name: t(&r["name"]), kind: t(&r["type"]).to_lowercase(), place: t(&r["location"]), group: t(&r["resourceGroup"]), sub: t(&r["subscriptionId"]).to_lowercase(), tags: r["tags"].as_object().map_or(BTreeMap::new(), |o| o.iter().map(|(k, v)| (k.clone(), t(v))).collect()), props: r["properties"].clone(), real: t(&r["id"]), by: t(&r["managedBy"]), sku: t(&r["sku"]["name"]), plan: r["plan"]["name"].is_string(), zones: r["zones"].as_array().into_iter().flatten().map(t).collect(), tier: t(&r["sku"]["tier"]) };
    v.groups = l.open(spot("Resource groups", "Every subscription", "groups").fix(READER), got(early.groups)).into_iter().map(thing).collect(); v.things = l.open(spot("Resources", "Every subscription", "resources").fix(READER), got(early.things)).into_iter().map(thing).collect();
    // The search can say nothing is in a subscription when something is, so an empty one gets asked directly.
    for s in &v.subs {
        if v.things.iter().any(|x| x.sub == s.id) { continue; } let at = spot("Resources", &s.name, &format!("/subscriptions/{}", s.id)).sub(&s.id).fix(READER);
        let n = l.open(at.clone(), z.arm(&format!("/subscriptions/{}/resources?api-version=2021-04-01&$top=5", s.id))).len(); if n > 0 { l.note(at, Trouble::new(How::Hidden, "Azure's search says it's empty, but there are resources in it. A role given on the subscription itself, or an hour's wait after a new one, usually fixes this.")); }
    }
    firewall_rules(z, &mut l, &mut v, say); cloud_rules(z, &mut l, &mut v, say); hubs(z, &mut l, &mut v, say); managed(z, &mut l, &mut v, say); say("Looking at what's backed up".into()); v.kept = l.open(spot("Backups", "Every vault you can see", "backups").fix("The Backup Reader role on your vaults, or Reader."), got(early.kept)).iter().filter_map(crate::moves::kept).collect(); v.copies = l.open(spot("Site Recovery", "Every vault you can see", "copies").fix("The Site Recovery Reader role on your vaults, or Reader."), got(early.copies)).iter().filter_map(crate::recover::copy).collect();
    if let Some(s) = v.subs.first() { let r = l.open(spot("Zones", "Which regions have them", "zones").sub(&s.id).fix(READER), z.arm(&format!("/subscriptions/{}/locations?api-version=2022-09-01", s.id))); v.zoned = r.iter().filter(|x| x["availabilityZoneMappings"].as_array().is_some_and(|a| !a.is_empty())).map(|x| t(&x["name"]).to_lowercase()).collect(); }
    say("Looking at recent changes".into());
    v.changes = l.open(spot("Changes", "The last 14 days", "changes").fix(READER), got(early.changes)).into_iter().map(|r| { let p = &r["properties"]; let a = &p["changeAttributes"]; Change { id: t(&r["id"]).to_lowercase(), at: when(&a["timestamp"]).unwrap_or(0), by: t(&a["changedBy"]), by_type: t(&a["changedByType"]), with: t(&a["clientType"]), kind: t(&p["changeType"]), target: t(&p["targetResourceId"]).to_lowercase(), props: p["changes"].as_object().map_or(vec![], |o| o.iter().take(40).map(|(k, c)| (k.clone(), t(&c["previousValue"]), t(&c["newValue"]))).collect()) } }).collect();
    v.changes.sort_by_key(|c| std::cmp::Reverse(c.at));
    app_ends(early.apps, &mut l, &mut v, say); vault_ends(z, &mut l, &mut v, say); say("Looking for what's mentioned but missing".into()); unseen(&mut l, &v);
    v.reads = l.close(); say("Reading policies and private names".into()); v.ground = early.ground.join().unwrap_or_default(); v.reads.sort_by(|a, b| (a.how.is_none(), a.how, &a.what, &a.name).cmp(&(b.how.is_none(), b.how, &b.what, &b.name))); crate::logs::noted("Read the inventory", &format!("{} subscriptions, {} resources", v.subs.len(), v.things.len()), &format!("{} questions asked, {} not answered in full", v.reads.len(), v.reads.iter().filter(|r| r.how.is_some()).count())); v
}
/// A policy's rules aren't in Azure's search, so each one is asked for. They're kept with the policy, so History shows when they change.
/// A Cloud NGFW's rules, the address lists they name, and whether anything in them waits to be deployed.
fn cloud_rules(z: &Az, l: &mut Ledger, v: &mut Inventory, say: &(impl Fn(String) + Sync)) { for x in v.things.iter_mut().filter(|x| x.kind == crate::grid::ngfw::STACK) {
    say(format!("Reading the rulestack {}", x.name)); let at = if x.real.is_empty() { x.id.clone() } else { x.real.clone() };
    for (what, path, k) in [("Cloud NGFW rules", "localRules", "runecloudRules"), ("Cloud NGFW address lists", "prefixlists", "runecloudPrefixes")] { let got = l.open(Spot::new(what, &x.name, &x.id).sub(&x.sub).fix(READER), z.arm(&format!("{at}/{path}?api-version=2025-10-08"))); if !l.bad(what, &x.id) && let Some(p) = x.props.as_object_mut() { p.insert(k.into(), got.into_iter().map(|g| serde_json::json!({ "name": g["name"], "properties": g["properties"] })).collect()); } }
    let what = "Cloud NGFW changes not deployed yet"; let got = l.open(Spot::new(what, &x.name, &x.id).sub(&x.sub).fix("A role with PaloAltoNetworks.Cloudngfw/localRulestacks/getChangeLog/action. Reader doesn't have it, Contributor does."), match z.pending(&at) { Ok(v) => Answer::got(vec![v]), Err(t) => Answer::no(t) }); if !l.bad(what, &x.id) && let Some(p) = x.props.as_object_mut() { /* Threat settings don't change where traffic can go. */ p.insert("runecloudPending".into(), got.iter().flat_map(|g| g["changes"].as_array().into_iter().flatten()).filter(|c| !c.as_str().is_some_and(|c| c.to_lowercase().contains("securityservices"))).cloned().collect()); }
} }
fn firewall_rules(z: &Az, l: &mut Ledger, v: &mut Inventory, say: &(impl Fn(String) + Sync)) { let is = |x: &Thing| x.kind == "microsoft.network/firewallpolicies"; let a = { let w: Vec<&Thing> = v.things.iter().filter(|x| is(x)).collect(); each(&w, &|i| say(format!("Reading firewall rules, {i} of {}", w.len())), |x| z.arm(&format!("{}/ruleCollectionGroups?api-version=2024-05-01", at(x)))) }; for (x, a) in v.things.iter_mut().filter(|x| is(x)).zip(a) { let at = Spot::new("Firewall rules", &x.name, &x.id).sub(&x.sub).fix(READER); let got = l.open(at, a); /* Some of them could be read as if they were all, so none are kept unless it's whole. */ if !l.bad("Firewall rules", &x.id) && let Some(p) = x.props.as_object_mut() { p.insert("runecloudRules".into(), got.into_iter().map(|g| serde_json::json!({ "name": g["name"], "properties": { "priority": g["properties"]["priority"], "ruleCollections": g["properties"]["ruleCollections"] } })).collect()); } } }
/// How a Virtual WAN hub routes isn't in Azure's search either. It takes all three lists to follow one.
fn hubs(z: &Az, l: &mut Ledger, v: &mut Inventory, say: &(impl Fn(String) + Sync)) { const ASK: [(&str, &str, &str); 4] = [("Hub connections", "hubVirtualNetworkConnections", "runecloudJoins"), ("Hub route tables", "hubRouteTables", "runecloudTables"), ("Hub routing intent", "routingIntent", "runecloudIntent"), ("Hub BGP peers", "bgpConnections", "runecloudPeers")]; let is = |x: &Thing| x.kind == "microsoft.network/virtualhubs" && x.props["virtualWan"]["id"].is_string(); let a = { let w: Vec<&Thing> = v.things.iter().filter(|x| is(x)).collect(); each(&w, &|i| say(format!("Reading how hubs route, {i} of {}", w.len())), |x| ASK.map(|(_, path, _)| z.arm(&format!("{}/{path}?api-version=2024-05-01", at(x))))) }; for (x, a) in v.things.iter_mut().filter(|x| is(x)).zip(a) { for ((what, _, k), a) in ASK.into_iter().zip(a) { let got = l.open(Spot::new(what, &x.name, &x.id).sub(&x.sub).fix(READER), a); if !l.bad(what, &x.id) && let Some(p) = x.props.as_object_mut() { p.insert(k.into(), got.into_iter().map(|g| { let mut q = g["properties"].clone(); if let Some(o) = q.as_object_mut() { for k in ["associatedConnections", "propagatingConnections"] { o.remove(k); } } serde_json::json!({ "id": g["id"], "name": g["name"], "properties": q }) }).collect()); } } } }
/// Rules from a network manager come before security groups. It can sit above anything you can see, so every network is asked.
/// Where that's refused, it's said once for the subscription.
fn managed(z: &Az, l: &mut Ledger, v: &mut Inventory, say: &(impl Fn(String) + Sync)) {
    let is = |x: &Thing| x.kind == "microsoft.network/virtualnetworks"; let mut a: HashMap<String, Answer<Value>> = { let w: Vec<&Thing> = v.things.iter().filter(|x| is(x)).collect(); let n = w.len(); let mut subs = HashSet::new(); let (first, rest): (Vec<&Thing>, Vec<&Thing>) = w.into_iter().partition(|x| subs.insert(x.sub.clone())); let ask = |l: &[&Thing], from: usize| l.iter().map(|x| x.id.clone()).zip(each(l, &|i| if i % 10 == 1 { say(format!("Looking for rules from a network manager, {} of {n}", from + i)); }, |x| z.admin_rules(at(x)))).collect::<Vec<_>>(); let a = ask(&first, 0);
        /* One no for a subscription is a no for all of it. */ let no: HashSet<&str> = first.iter().zip(&a).filter(|(_, a)| a.1.refused()).map(|(x, _)| x.sub.as_str()).collect(); let rest: Vec<&Thing> = rest.into_iter().filter(|x| !no.contains(x.sub.as_str())).collect(); let b = ask(&rest, first.len()); a.into_iter().chain(b).collect() };
    let mut shut: HashSet<String> = HashSet::new(); for x in v.things.iter_mut().filter(|x| is(x)) {
        if shut.contains(&x.sub) { continue; } let Some(a) = a.remove(&x.id) else { continue }; let what = "Network manager rules"; if a.refused() { shut.insert(x.sub.clone()); let key = format!("{}#manager", x.sub); l.open(Spot::new(what, "Every network in the subscription", &key).sub(&x.sub).fix("A role with Microsoft.Network/virtualNetworks/listNetworkManagerEffectiveSecurityAdminRules/action. Reader doesn't have it, Network Contributor does."), a); continue; }
        let got = l.open(Spot::new(what, &x.name, &x.id).sub(&x.sub).fix(READER), a); if !l.bad(what, &x.id) && let Some(p) = x.props.as_object_mut() { p.insert("runecloudAdmin".into(), got.into_iter().map(|g| serde_json::json!({ "id": g["id"], "properties": g["properties"] })).collect()); }
    }
}
fn app_ends(asked: [Asked; 2], l: &mut Ledger, v: &mut Inventory, say: &(impl Fn(String) + Sync)) {
    say("Checking app secrets in Entra".into());
    for ((what, path), a) in [("App registrations", "applications"), ("Enterprise apps", "servicePrincipals")].into_iter().zip(asked) {
        let mut a = l.open(Spot::new(what, what, path).fix("The Directory Readers role in Entra, or higher."), got(a));
        for x in &mut a { for (k, w) in [("passwordCredentials", "App secret"), ("keyCredentials", "App certificate")] { for c in x[k].as_array().into_iter().flatten() { let hint = t(&c["displayName"]); v.ends.push(Ends { what: w.into(), name: t(&x["displayName"]), on: if hint.is_empty() { what.into() } else { hint }, sub: String::new(), at: when(&c["endDateTime"]), off: false }); } } }
    }
}
fn vault_ends(z: &Az, l: &mut Ledger, v: &mut Inventory, say: &(impl Fn(String) + Sync)) {
    let vaults: Vec<&Thing> = v.things.iter().filter(|x| x.kind == "microsoft.keyvault/vaults").collect(); let total = vaults.len(); if total == 0 { return; }
    let spots = |x: &Thing| [("Secrets", "secrets"), ("Keys", "keys"), ("Certificates", "certificates")].map(|(w, p)| { let fix = if x.props["enableRbacAuthorization"] == false { format!("An access policy on it with List for {p}.") } else { "The Key Vault Reader role on it. That shows names and dates, never the values.".into() }; (Spot::new(w, &x.name, &x.id).sub(&x.sub).fix(fix), p) });
    l.owe(vaults.iter().flat_map(|x| spots(x).map(|s| s.0))); let next = Mutex::new(vaults.iter()); let (tx, rx) = mpsc::channel(); let mut found = vec![];
    thread::scope(|s| {
        for _ in 0..8.min(total) { let (tx, next) = (tx.clone(), &next); s.spawn(move || while let Some(x) = { let n = next.lock().unwrap().next(); n } { let uri = t(&x.props["vaultUri"]); let uri = if uri.is_empty() { format!("https://{}.vault.azure.net/", x.name) } else { uri }; let a: Vec<(Spot, Answer<Value>)> = spots(x).into_iter().map(|(sp, p)| (sp, z.vault(&uri, p))).collect(); if tx.send((x, a)).is_err() { return; } }); } drop(tx);
        for (n, (x, a)) in rx.into_iter().enumerate() {
            say(format!("Checking key vaults, {} of {total}", n + 1));
            for (sp, a) in a { let w = sp.what.trim_end_matches('s').to_string(); for i in l.open(sp, a) { if i["managed"] == true { continue; } let id = t(&i["id"]); let id = if id.is_empty() { t(&i["kid"]) } else { id }; found.push(Ends { what: w.clone(), name: id.trim_end_matches('/').rsplit('/').next().unwrap_or("").into(), on: x.name.clone(), sub: x.sub.clone(), at: when(&i["attributes"]["exp"]), off: i["attributes"]["enabled"] == false }); } }
        }
    });
    v.ends.extend(found); v.ends.sort_by(|a, b| (a.at.is_none(), a.at, &a.name, &a.on).cmp(&(b.at.is_none(), b.at, &b.name, &b.on)));
}
/// Things in the inventory point at others. Any that aren't in it are a gap, or were deleted.
fn unseen(l: &mut Ledger, v: &Inventory) {
    let subs: HashSet<&str> = v.subs.iter().map(|s| s.id.as_str()).collect(); let have: HashSet<&str> = v.things.iter().map(|x| x.id.as_str()).collect(); let groups: HashSet<&str> = v.groups.iter().map(|x| x.id.as_str()).collect();
    let mut by_sub: BTreeMap<String, (HashSet<String>, HashSet<String>)> = BTreeMap::new(); let mut lost: BTreeMap<String, (bool, HashSet<String>)> = BTreeMap::new();
    for x in &v.things { mentions(&x.props, &mut |id| { let Some((s, rg, one)) = top(id) else { return }; if !subs.contains(s.as_str()) { let e = by_sub.entry(s).or_default(); if let Some(o) = one { e.0.insert(o); } e.1.insert(x.name.clone()); } else if let Some(o) = one && !have.contains(o.as_str()) { let gone = rg.is_some_and(|g| !groups.contains(g.as_str())); let e = lost.entry(o).or_insert((gone, HashSet::new())); e.1.insert(x.name.clone()); } }); }
    let list = |s: &HashSet<String>| { let mut a: Vec<&String> = s.iter().collect(); a.sort(); let n = a.len(); let w = a.into_iter().take(3).cloned().collect::<Vec<_>>().join(", "); if n > 3 { format!("{w} and {} more", n - 3) } else { w } };
    for (s, (ids, by)) in by_sub { let names: HashSet<String> = ids.iter().filter_map(|i| i.rsplit('/').next().map(String::from)).collect(); l.note(Spot::new("Subscription", &s, &format!("/subscriptions/{s}")).fix(READER), Trouble::new(How::Hidden, format!("You can't see this subscription, but something in it is in use. Mentioned by {}{}.", list(&by), if names.is_empty() { String::new() } else { format!(". It holds {}", list(&names)) }))); }
    for (id, (gone, by)) in lost { let p: Vec<&str> = id.trim_matches('/').split('/').collect(); let k = kind_word(&format!("{}/{}", p[5], p[6])); l.note(Spot::new(&k, p[7], &id).sub(p[1]), Trouble::new(How::Missing, format!("Mentioned by {}, but {}. It was probably deleted, or you can't see it.", list(&by), if gone { "its resource group isn't in your list either" } else { "it isn't in its resource group" }))); }
}

/// A gap someone has looked at and accepted, with what they knew then.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Known { pub how: Option<How>, pub note: String, pub at: i64 }
pub type Knowns = HashMap<String, Known>;
impl Inventory {
    pub fn gaps(&self) -> impl Iterator<Item = &Read> { self.reads.iter().filter(|r| r.how.is_some()).chain(self.costs.gaps()).chain(self.code.gaps()).chain(self.health.gaps()).chain(self.moving.gaps()).chain(self.access.gaps()).chain(self.safety.gaps()).chain(self.comply.gaps()).chain(self.ground.gaps()).chain(self.fit.gaps()) }
    /// Gaps about one place, for one reason, belong together: a vault whose secrets, keys and certificates are all refused.
    pub fn blind(&self) -> Vec<Vec<&Read>> { let (mut o, mut at): (Vec<Vec<&Read>>, HashMap<(&str, Option<How>), usize>) = Default::default(); for g in self.gaps() { let k = *at.entry((g.id.as_str(), g.how)).or_insert_with(|| { o.push(vec![]); o.len() - 1 }); o[k].push(g); } o }
    /// Vaults and Entra lists whose end dates aren't all known, so a list of what's ending can say it's not everything.
    pub fn undated(&self) -> usize { self.blind().iter().filter(|b| b.iter().any(|r| ["Secrets", "Keys", "Certificates", "App registrations", "Enterprise apps"].contains(&r.what.as_str()))).map(|b| &b[0].id).collect::<HashSet<_>>().len() }
    /// Still needs someone to look. A gap that was accepted comes back if the reason for it changes.
    pub fn open_gap(r: &Read, k: &Knowns) -> bool { k.get(&r.key).is_none_or(|k| k.how != r.how) }
    pub fn sub_name(&self, id: &str) -> String { self.subs.iter().find(|s| s.id == id).map_or(id.to_string(), |s| s.name.clone()) }
    /// A role in PIM that isn't on, and covers this place.
    pub fn waiting(&self, r: &Read) -> Option<&Role> {
        if !matches!(r.how, Some(How::Denied | How::Hidden)) { return None; } let path = self.subs.iter().find(|s| s.id == r.sub).map(|s| &s.path);
        self.roles.iter().filter(|o| !o.on && !self.roles.iter().any(|a| a.on && a.name == o.name && a.scope == o.scope)).find(|o| r.id.starts_with(&o.scope) || path.is_some_and(|p| p.iter().any(|g| *g == o.scope_name)))
    }
    /// Azure forgets changes after 14 days, so keep the ones seen before.
    pub fn remember(&mut self, old: &Inventory) { if old.tenant != self.tenant { return; } let have: HashSet<String> = self.changes.iter().map(|c| c.id.clone()).collect(); self.changes.extend(old.changes.iter().filter(|c| !have.contains(&c.id)).cloned()); self.changes.sort_by_key(|c| std::cmp::Reverse(c.at)); self.changes.truncate(20_000); }
    /// Networks and their ranges, for checking plans against.
    pub fn ranges(&self) -> Vec<(String, String)> { self.things.iter().filter(|x| x.kind == "microsoft.network/virtualnetworks").flat_map(|x| x.props["addressSpace"]["addressPrefixes"].as_array().into_iter().flatten().map(|p| (x.id.clone(), t(p))).collect::<Vec<_>>()).collect() }
}
