//! A made-up Azure, for tests and for trying the app without one. Everything in it is invented.
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Read, Write}, net::{TcpListener, TcpStream}, sync::{Arc, Mutex}, thread};

pub const HUB: &str = "11111111-aaaa-4000-8000-000000000001"; pub const APP: &str = "11111111-aaaa-4000-8000-000000000002"; pub const OLD: &str = "11111111-aaaa-4000-8000-000000000003"; pub const LOST: &str = "99999999-bbbb-4000-8000-000000000009"; pub const LISTED: &str = "99999999-bbbb-4000-8000-000000000008";
#[derive(Clone, Copy, PartialEq, Debug)] pub enum Break { No, Refuse, Crash, Garbage, Drop }
pub struct Azure { pub base: String, /** Every question asked so far. */ pub asked: Arc<Mutex<Vec<String>>>, /** One question that goes wrong. */ pub broken: Arc<Mutex<(String, Break)>> }
fn day(n: i64) -> i64 { jiff::Timestamp::now().as_second() + n * 86_400 + 3600 }
fn stamp(n: i64) -> String { jiff::Timestamp::from_second(day(n)).unwrap().to_string() }
fn no(code: &str, m: &str) -> (u16, Value) { (403, json!({ "error": { "code": "Forbidden", "message": m, "innererror": { "code": code } } })) }

impl Azure {
    pub fn start() -> Self {
        let l = TcpListener::bind("127.0.0.1:0").unwrap(); let base = format!("http://{}", l.local_addr().unwrap()); let (asked, broken) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new((String::new(), Break::No)))); let (a, b, u) = (asked.clone(), broken.clone(), base.clone());
        thread::spawn(move || for s in l.incoming().flatten() { let (a, b, u) = (a.clone(), b.clone(), u.clone()); thread::spawn(move || { serve(s, &a, &b, &u); }); }); Self { base, asked, broken }
    }
}
fn serve(s: TcpStream, asked: &Mutex<Vec<String>>, broken: &Mutex<(String, Break)>, base: &str) -> Option<()> {
    let mut r = BufReader::new(s.try_clone().ok()?); let mut first = String::new(); r.read_line(&mut first).ok()?; let mut n = 0; let mut signed = false;
    loop { let mut h = String::new(); r.read_line(&mut h).ok()?; let h = h.trim().to_lowercase(); if h.is_empty() { break; } if let Some(v) = h.strip_prefix("content-length:") { n = v.trim().parse().ok()?; } signed |= h == "authorization: bearer made-up"; }
    let mut b = vec![0; n]; r.read_exact(&mut b).ok()?; let body: Value = serde_json::from_slice(&b).unwrap_or(Value::Null); let path = first.split(' ').nth(1)?; let mut key = path.split('?').next()?.to_string(); if let Some(q) = body["query"].as_str() { key = format!("search {}", q.split(' ').next()?); if body["options"]["$skipToken"].is_string() { key += " more"; } } if path.contains("skip=") { key += " more"; }
    asked.lock().unwrap().push(key.clone()); let br = { let b = broken.lock().unwrap(); if b.0 == key { b.1 } else { Break::No } };
    let (code, v) = match br { Break::Drop => return None, Break::Refuse => (403, json!({ "error": { "code": "AuthorizationFailed", "message": "The client does not have authorization." } })), Break::Crash => (500, json!({})), Break::Garbage => (200, json!({ "surprise": true })), Break::No if !signed => (401, json!({})), Break::No => answer(&key, base) };
    let t = v.to_string(); write!(&s, "HTTP/1.1 {code} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{t}", t.len()).ok()
}
fn id(sub: &str, rg: &str, kind: &str, name: &str) -> String { format!("/subscriptions/{sub}/resourceGroups/{rg}/providers/{kind}/{name}") }
fn thing(sub: &str, rg: &str, kind: &str, name: &str, props: Value) -> Value { json!({ "id": id(sub, rg, kind, name), "name": name, "type": kind.to_lowercase(), "location": "canadacentral", "resourceGroup": rg, "subscriptionId": sub, "tags": { "owner": "platform" }, "properties": props }) }
fn things() -> Vec<Value> {
    let vault = |s, g, n: &str, rbac: bool| thing(s, g, "Microsoft.KeyVault/vaults", n, json!({ "vaultUri": format!("https://{n}.vault.azure.net/"), "enableRbacAuthorization": rbac })); let peer = |s, g, n| json!({ "properties": { "remoteVirtualNetwork": { "id": id(s, g, "Microsoft.Network/virtualNetworks", n) }, "peeringState": "Connected" } });
    let mut v = vec![
        thing(HUB, "rg-hub-network", "Microsoft.Network/virtualNetworks", "vnet-hub-001", json!({ "addressSpace": { "addressPrefixes": ["10.20.0.0/22"] }, "virtualNetworkPeerings": [peer(APP, "rg-payroll-dev", "vnet-payroll-dev-001"), peer(LOST, "rg-legacy", "vnet-legacy-core")] })),
        thing(HUB, "rg-hub-network", "Microsoft.Network/azureFirewalls", "afw-hub-001", json!({ "firewallPolicy": { "id": id(HUB, "rg-hub-network", "Microsoft.Network/firewallPolicies", "afwp-hub-001") } })), thing(HUB, "rg-hub-network", "Microsoft.Network/firewallPolicies", "afwp-hub-001", json!({})),
        vault(HUB, "rg-hub-security", "kv-hub-certs-001", true), vault(HUB, "rg-hub-security", "kv-hub-private-001", true), thing(HUB, "rg-hub-logs", "Microsoft.OperationalInsights/workspaces", "log-hub-001", json!({})),
        thing(APP, "rg-payroll-dev", "Microsoft.Network/virtualNetworks", "vnet-payroll-dev-001", json!({ "addressSpace": { "addressPrefixes": ["10.21.4.0/24"] }, "subnets": [{ "properties": { "routeTable": { "id": id(APP, "rg-payroll-dev", "Microsoft.Network/routeTables", "rt-payroll-dev-001") } } }] })),
        vault(APP, "rg-payroll-dev", "kv-payroll-dev-001", true), vault(APP, "rg-payroll-dev", "kv-vendor-001", false), thing(APP, "rg-payroll-dev", "Microsoft.Sql/servers", "sql-payroll-dev-001", json!({ "publicNetworkAccess": "Disabled" })), thing(APP, "rg-payroll-dev", "Microsoft.Storage/storageAccounts", "sapayrolldev001", json!({ "allowBlobPublicAccess": false })),
        thing(APP, "rg-payroll-dev", "Microsoft.Network/privateEndpoints", "pe-sql-payroll-dev-001", json!({ "subnet": { "id": format!("{}/subnets/snet-pe", id(APP, "rg-payroll-dev", "Microsoft.Network/virtualNetworks", "vnet-payroll-dev-001")) } })),
    ]; for n in 1..=9 { v.push(thing(APP, "rg-payroll-dev", "Microsoft.Compute/virtualMachines", &format!("vm-payroll-{n:02}"), json!({ "hardwareProfile": { "vmSize": "Standard_D2s_v5" } }))); } v
}
fn answer(k: &str, base: &str) -> (u16, Value) {
    let list = |v: Value| (200, json!({ "value": v })); let search = |v: Vec<Value>, part: usize| { let n = v.len(); let cut = n / 2; let (d, s) = if n < 4 { (v, Value::Null) } else if part == 0 { (v[..cut].to_vec(), json!("next")) } else { (v[cut..].to_vec(), Value::Null) }; (200, json!({ "totalRecords": n, "count": d.len(), "data": d, "resultTruncated": "false", "$skipToken": s })) }; let part = usize::from(k.ends_with(" more"));
    let role = |n: &str, s: &str, sn: &str| json!({ "properties": { "scope": s, "endDateTime": stamp(61), "expandedProperties": { "roleDefinition": { "displayName": n }, "scope": { "displayName": sn } } } });
    match k.trim_end_matches(" more") {
        "/subscriptions" => list([(HUB, "sub-hub-prod-001"), (APP, "sub-payroll-nonprod-001"), (OLD, "Old provider subscription")].map(|(i, n)| json!({ "subscriptionId": i, "displayName": n, "state": "Enabled" })).to_vec().into()),
        "/providers/Microsoft.Management/getEntities" => { let e = |k: &str, n: &str, d: &str, p: &str, chain: Value| json!({ "id": format!("/providers/Microsoft.Management/managementGroups/{n}"), "type": if k == "s" { "/subscriptions" } else { "Microsoft.Management/managementGroups" }, "name": n, "properties": { "displayName": d, "permissions": p, "parentDisplayNameChain": chain } }); let c = json!(["Tenant Root Group", "Platform"]);
            list(json!([e("g", "mg-platform", "Platform", "view", json!(["Tenant Root Group"])), e("g", "mg-finance", "Finance", "noaccess", json!(["Tenant Root Group"])), e("s", HUB, "sub-hub-prod-001", "view", c.clone()), e("s", APP, "sub-payroll-nonprod-001", "view", json!(["Tenant Root Group", "Workloads"])), e("s", LISTED, "sub-finance-prod-001", "noaccess", json!(["Tenant Root Group", "Finance"]))])) }
        "/providers/Microsoft.Authorization/roleEligibilityScheduleInstances" => list(json!([role("Key Vault Reader", &format!("/subscriptions/{APP}"), "sub-payroll-nonprod-001")])), "/providers/Microsoft.Authorization/roleAssignmentScheduleInstances" => list(json!([role("Reader", &format!("/subscriptions/{HUB}"), "sub-hub-prod-001")])),
        "search resources" => search(things(), part), "search resourcecontainers" => search([(HUB, "rg-hub-network"), (HUB, "rg-hub-security"), (HUB, "rg-hub-logs"), (APP, "rg-payroll-dev")].iter().map(|(s, g)| json!({ "id": format!("/subscriptions/{s}/resourceGroups/{g}"), "name": g, "type": "microsoft.resources/subscriptions/resourcegroups", "location": "canadacentral", "subscriptionId": s, "tags": null, "properties": {} })).collect(), part),
        "search resourcechanges" => search([(0, "alex@contoso.example", "Azure Portal", "vnet-payroll-dev-001", "Microsoft.Network/virtualNetworks"), (-1, "terraform-pipeline", "Terraform", "sapayrolldev001", "Microsoft.Storage/storageAccounts"), (-6, "sam@contoso.example", "Azure CLI", "sql-payroll-dev-001", "Microsoft.Sql/servers")].iter().enumerate().map(|(n, (d, by, with, name, kind))| json!({ "id": format!("change-{n}"), "properties": { "targetResourceId": id(APP, "rg-payroll-dev", kind, name), "changeType": "Update", "changeAttributes": { "timestamp": stamp(*d), "changedBy": by, "clientType": with }, "changes": { "tags.owner": { "previousValue": "nobody", "newValue": "platform" } } } })).collect(), part),
        "/graph/v1.0/applications" if part == 0 => (200, json!({ "value": [{ "displayName": "terraform-pipeline", "passwordCredentials": [{ "displayName": "GitHub", "endDateTime": stamp(9) }], "keyCredentials": [] }], "@odata.nextLink": format!("{base}/graph/v1.0/applications?skip=1") })), "/graph/v1.0/applications" => list(json!([{ "displayName": "Payroll sync", "passwordCredentials": [{ "displayName": null, "endDateTime": stamp(-3) }], "keyCredentials": [] }])),
        "/graph/v1.0/servicePrincipals" => list(json!([{ "displayName": "Expense tool", "passwordCredentials": [], "keyCredentials": [{ "displayName": "CN=Sign-in", "endDateTime": stamp(48) }] }])),
        p if p == format!("/subscriptions/{OLD}/resources") => list(json!([{ "id": id(OLD, "rg-old", "Microsoft.Web/sites", "old-site") }])), p if p.ends_with("/resources") => list(json!([])),
        p if p.starts_with("/vaults/kv-payroll-dev-001") => no("ForbiddenByRbac", "Caller is not authorized to perform action on resource."), p if p.starts_with("/vaults/kv-hub-private-001") => no("ForbiddenByConnection", "Public network access is disabled and request is not from a trusted service nor via an approved private link."),
        "/vaults/kv-vendor-001/secrets" => no("AccessDenied", "The user does not have secrets list permission on key vault."), "/vaults/kv-vendor-001/keys" => list(json!([])),
        p if p.starts_with("/vaults/kv-") => { let k = p.rsplit('/').next().unwrap(); let i = |n: &str, d: Option<i64>, managed: bool| { let mut v = json!({ "id": format!("https://v.vault.azure.net/{k}/{n}"), "attributes": { "enabled": true, "exp": d.map(day) }, "managed": managed }); if k == "keys" { v["kid"] = v["id"].take(); } v }; list(match k { "certificates" => json!([i("wildcard-contoso", Some(23), false), i("vpn-gateway", Some(400), false)]), "secrets" => json!([i("wildcard-contoso", Some(23), true), i("smtp-relay", Some(12), false), i("break-glass", None, false)]), _ => json!([i("disk-encryption", None, false)]) }) }
        _ => (404, json!({ "error": { "code": "NotFound", "message": k } })),
    }
}

#[cfg(test)]
mod tests {
    use super::*; use crate::{answer::How, azure::{Az, Who}, inventory::{Inventory, Known, Knowns, gather}}; use std::collections::HashMap;
    fn run(a: &Azure) -> Inventory { gather(&Az::pretend(&a.base), &Who { name: "me".into(), tenant: "t".into(), tenant_name: String::new() }, |_| {}) }
    fn gap(v: &Inventory, what: &str, name: &str) -> Option<How> { v.reads.iter().find(|r| r.what == what && r.name == name).unwrap_or_else(|| panic!("no word on {what} {name}")).how }
    #[test] fn sees_and_says_what_it_cannot() {
        let a = Azure::start(); let v = run(&a); assert_eq!((v.subs.len(), v.groups.len(), v.things.len()), (3, 4, things().len())); assert_eq!(v.subs[0].path, ["Tenant Root Group", "Platform"]);
        for w in ["Secrets", "Keys", "Certificates"] { assert_eq!(gap(&v, w, "kv-hub-certs-001"), None); assert_eq!(gap(&v, w, "kv-payroll-dev-001"), Some(How::Denied)); assert_eq!(gap(&v, w, "kv-hub-private-001"), Some(How::Blocked)); } assert_eq!(gap(&v, "Secrets", "kv-vendor-001"), Some(How::Denied)); assert_eq!(gap(&v, "Keys", "kv-vendor-001"), None);
        assert_eq!(gap(&v, "Subscription", LOST), Some(How::Hidden)); assert_eq!(gap(&v, "Subscription", "sub-finance-prod-001"), Some(How::Hidden)); assert_eq!(gap(&v, "Management group", "Finance"), Some(How::Denied)); assert_eq!(gap(&v, "Resources", "Old provider subscription"), Some(How::Hidden)); assert_eq!(gap(&v, "Route table", "rt-payroll-dev-001"), Some(How::Missing));
        let lost = v.reads.iter().find(|r| r.name == LOST).unwrap(); assert!(lost.why.contains("vnet-hub-001") && lost.why.contains("vnet-legacy-core"), "{}", lost.why);
        let r = v.reads.iter().find(|r| r.name == "kv-payroll-dev-001").unwrap(); assert_eq!(v.waiting(r).unwrap().name, "Key Vault Reader"); assert!(r.fix.contains("Key Vault Reader")); assert!(v.reads.iter().find(|r| r.what == "Secrets" && r.name == "kv-vendor-001").unwrap().fix.contains("access policy"));
        let e: Vec<_> = v.ends.iter().map(|e| (e.what.as_str(), e.name.as_str())).collect(); assert_eq!(e, [("App secret", "Payroll sync"), ("App secret", "terraform-pipeline"), ("Secret", "smtp-relay"), ("Certificate", "wildcard-contoso"), ("Certificate", "wildcard-contoso"), ("App certificate", "Expense tool"), ("Certificate", "vpn-gateway"), ("Certificate", "vpn-gateway"), ("Secret", "break-glass"), ("Key", "disk-encryption")][..e.len().min(10)].to_vec()); assert_eq!(v.changes[0].by, "alex@contoso.example");
        // Accepting a gap quiets it, until the reason changes.
        let mut k: Knowns = HashMap::new(); assert!(Inventory::open_gap(r, &k)); k.insert(r.key.clone(), Known { how: r.how, note: "Payroll's own".into(), at: 1 }); assert!(!Inventory::open_gap(r, &k)); let mut r2 = r.clone(); r2.how = Some(How::Blocked); assert!(Inventory::open_gap(&r2, &k));
        let mut w = v.clone(); w.changes.clear(); w.remember(&v); assert_eq!(w.changes.len(), 3); w.remember(&v); assert_eq!(w.changes.len(), 3);
    }
    /// The rule, held to: whatever goes wrong with any single question, it shows up as a gap that wasn't there before.
    #[test] fn every_question_can_fail_and_none_fails_quietly() {
        let a = Azure::start(); let v = run(&a); let good: Vec<_> = v.gaps().map(|g| (g.key.clone(), g.how)).collect(); let mut all = a.asked.lock().unwrap().clone(); all.sort(); all.dedup(); assert!(all.len() > 22, "{all:?}");
        for q in &all { for b in [Break::Refuse, Break::Crash, Break::Garbage, Break::Drop] {
            // These two already say no.
            if q.contains("kv-payroll-dev-001") || q.contains("kv-hub-private-001") || q == "/vaults/kv-vendor-001/secrets" { continue; }
            *a.broken.lock().unwrap() = (q.clone(), b); let v = run(&a); let new: Vec<_> = v.gaps().filter(|g| !good.contains(&(g.key.clone(), g.how))).collect(); assert!(!new.is_empty(), "{q} went wrong ({b:?}) and nothing said so"); assert!(new.iter().all(|g| !g.why.is_empty()), "{q} {b:?}");
            if b == Break::Refuse { assert!(new.iter().any(|g| g.how == Some(How::Denied) || g.how == Some(How::Partial) && g.why.contains("permission")), "{q}: {new:?}"); }
        } }
    }
    #[test] fn nobody_home() { let z = Az::with(Box::new(|_| Err("Nobody is signed in.".into()))); let v = gather(&z, &Who::default(), |_| {}); assert!(v.things.is_empty() && v.gaps().count() > 6); assert!(v.gaps().any(|g| g.what == "Access")); }
    #[test] fn keeps_the_sign_in_to_itself() { let a = Azure::start(); let mut z = Az::pretend(&a.base); z.vaults = None; let mut l = crate::answer::Ledger::default(); for u in ["https://evil.example/", "http://kv.vault.azure.net/", "https://kv.vault.azure.net.evil.example/", "https://a@b.vault.azure.net/", "https:///x.vault.azure.net"] { l.open(crate::answer::Spot::new("x", u, u), z.vault(u, "secrets")); } assert!(l.close().iter().all(|r| r.how == Some(How::Failed) && r.why.contains("isn't one RuneCloud"))); }
}
