//! What a plan would do to the bill, at Azure's public list prices.
//!
//! Only sizes and regions are ever asked about, and nobody has to sign in for it. Anything without a known price
//! is listed as such, so the total never passes for the whole of it.
use crate::{azure, costs::cash, plan::{Act, Plan}};
use serde_json::Value;
use std::{collections::HashMap, sync::Mutex};

#[path = "sql.rs"] mod sql;
/// Where a plan's reader leaves the region of a database's server, which the database itself doesn't say.
pub const HOME: &str = "runecloud_home";
pub const PRICES: &str = "https://prices.azure.com"; const HOURS: f64 = 730.;
#[derive(Debug, Clone, PartialEq)] pub struct Part { pub what: String, service: &'static str, region: Option<String>, skus: Vec<String>, meter: Option<String>, product: Product, times: f64 }
#[derive(Debug, Clone, PartialEq)] enum Product { Any, Is(String), Windows(bool), Linux(bool) }
/// What it takes to price something.
#[derive(Debug, Clone, Default, PartialEq)] pub enum Need { /** Isn't there. */ #[default] Nothing, Free, /** Charged by how much it's used. */ Use, Unknown(String), Parts(Vec<Part>, /** What isn't in it. */ &'static str) }

fn s<'a>(v: &'a Value, k: &str) -> &'a str { v[k].as_str().unwrap_or("") }
fn part(what: &str, service: &'static str) -> Part { Part { what: what.into(), service, region: None, skus: vec![], meter: None, product: Product::Any, times: 1. } }
const TIERS: [(f64, i32); 14] = [(4., 1), (8., 2), (16., 3), (32., 4), (64., 6), (128., 10), (256., 15), (512., 20), (1024., 30), (2048., 40), (4096., 50), (8192., 60), (16384., 70), (32767., 80)];
/// The GB a disk this big is charged for.
pub fn tier(gb: f64) -> Option<f64> { TIERS.iter().find(|x| gb <= x.0).map(|x| x.0) }
/// The size a disk is charged as. Azure rounds up.
fn disk(kind: &str, gb: f64, region: &str) -> Option<Part> {
    let (k, z) = kind.split_once('_')?; let (l, name) = match k { "Premium" => ("P", "Premium SSD Managed Disks"), "StandardSSD" => ("E", "Standard SSD Managed Disks"), "Standard" => ("S", "Standard HDD Managed Disks"), _ => return None }; if !["LRS", "ZRS"].contains(&z) { return None; }
    let n = TIERS.into_iter().find(|x| gb <= x.0 && (l != "S" || x.1 >= 4))?.1; let sku = format!("{l}{n} {z}"); Some(Part { region: Some(region.into()), skus: vec![sku.clone()], meter: Some(format!("{sku} Disk")), product: Product::Is(name.into()), ..part(&format!("a {gb:.0} GB disk"), "Storage") })
}
/// `v` is one side of a change, `u` marks what isn't known until the apply.
pub fn need(kind: &str, v: &Value, u: &Value) -> Need {
    if v.is_null() { return Need::Nothing; } let region = s(v, "location").to_lowercase().replace(' ', ""); let later = |ks: &[&str]| ks.iter().find(|k| u[**k] == true || u[**k].as_array().is_some_and(|a| a.iter().any(|x| *x == true))).map(|k| Need::Unknown(format!("Its {} isn't known until after the apply.", k.trim_end_matches("_gb").replace('_', " ")))); let at = |p: Part| Part { region: Some(region.clone()), ..p }; let one = |p: Part, note| Need::Parts(vec![p], note);
    if let Some(n) = sql::need(kind, v, u) { return n; }
    match kind {
        "azurerm_linux_virtual_machine" | "azurerm_windows_virtual_machine" => {
            if let Some(n) = later(&["size", "location"]) { return n; } if s(v, "priority") == "Spot" { return Need::Unknown("Spot prices move, so there's no fixed one.".into()); } let win = kind.contains("windows") && !s(v, "license_type").starts_with("Windows_"); let size = s(v, "size"); if size.is_empty() { return Need::Unknown("The plan doesn't say its size.".into()); }
            let mut p = vec![at(Part { skus: vec![size.into()], product: Product::Windows(win), ..part(size, "Virtual Machines") })]; let d = &v["os_disk"][0]; let system = d["disk_size_gb"].as_f64().and_then(|g| disk(s(d, "storage_account_type"), g, &region)); let known = system.is_some(); p.extend(system); Need::Parts(p, if known { "running all month, without traffic" } else { "running all month, without its system disk or traffic" })
        }
        "azurerm_managed_disk" => { if let Some(n) = later(&["storage_account_type", "disk_size_gb", "location"]) { return n; } let Some(gb) = v["disk_size_gb"].as_f64() else { return Need::Unknown("The plan doesn't say how big it is.".into()) }; disk(s(v, "storage_account_type"), gb, &region).map_or(Need::Unknown(format!("RuneCloud can't price {} disks.", s(v, "storage_account_type"))), |p| one(p, "")) }
        "azurerm_public_ip" => { let b = s(v, "sku") == "Basic"; one(Part { meter: Some(format!("{} IPv4 {} Public IP", if b { "Basic" } else { "Standard" }, if b && s(v, "allocation_method") == "Dynamic" { "Dynamic" } else { "Static" })), product: Product::Is("IP Addresses".into()), ..at(part("public address", "Virtual Network")) }, "") }
        "azurerm_service_plan" => { if let Some(n) = later(&["sku_name", "os_type", "location"]) { return n; } let k = s(v, "sku_name"); match k { "F1" | "D1" | "SHARED" => return Need::Free, "Y1" | "FC1" => return Need::Use, k if k.starts_with("EP") || k.starts_with('I') || k.starts_with("WS") => return Need::Unknown(format!("RuneCloud can't price {k} plans yet.")), _ => {} } let n = v["worker_count"].as_f64().unwrap_or(1.); one(at(Part { skus: vec![k.into(), k.replacen('v', " v", 1)], product: Product::Linux(s(v, "os_type").contains("Linux")), times: n, ..part(&if n > 1. { format!("{k}, {n:.0} of them") } else { k.to_string() }, "Azure App Service") }), "") }
        "azurerm_firewall" => { if let Some(n) = later(&["sku_tier", "sku_name"]) { return n; } let (t, hub) = (s(v, "sku_tier"), s(v, "sku_name") == "AZFW_Hub"); one(at(Part { meter: Some(match (hub, t) { (true, "Standard") => "Standard Secure Virtual Hub Deployment".into(), (true, t) => format!("{t} Secured Virtual Hub Deployment"), (_, t) => format!("{t} Deployment") }), ..part(&format!("{t} firewall"), "Azure Firewall") }), "without the traffic through it") }
        "azurerm_bastion_host" => { let k = if s(v, "sku").is_empty() { "Basic" } else { s(v, "sku") }; if k == "Developer" { return Need::Free; } one(at(Part { meter: Some(format!("{k} Gateway")), ..part(&format!("{k} Bastion"), "Azure Bastion") }), "without traffic") }
        "azurerm_nat_gateway" => one(at(Part { meter: Some("Standard Gateway".into()), ..part("NAT gateway", "NAT Gateway") }), "without the traffic through it"),
        "azurerm_private_endpoint" => one(at(Part { meter: Some("Standard Private Endpoint".into()), ..part("private endpoint", "Virtual Network") }), "without traffic"),
        "azurerm_virtual_network_gateway" => { let k = s(v, "sku"); if s(v, "type") != "Vpn" { return Need::Unknown("RuneCloud can't price ExpressRoute gateways yet.".into()); } one(at(Part { meter: Some(if k == "Basic" { "Basic Gateway".into() } else { k.into() }), ..part(k, "VPN Gateway") }), "without its connections or traffic") }
        "azurerm_application_gateway" => { let k = s(&v["sku"][0], "name"); let p = match k { "Standard_v2" => "Application Gateway Standard v2", "WAF_v2" => "Application Gateway WAF v2", _ => return Need::Unknown(format!("RuneCloud can't price {k} gateways.")) }; one(at(Part { meter: Some("Standard Fixed Cost".into()), product: Product::Is(p.into()), ..part(k, "Application Gateway") }), "without its capacity units, which grow with use") }
        "azurerm_lb" => if s(v, "sku") == "Basic" { Need::Free } else { one(at(Part { meter: Some("Standard Included LB Rules and Outbound Rules".into()), ..part("load balancer", "Load Balancer") }), "with up to 5 rules, without traffic") },
        "azurerm_linux_web_app" | "azurerm_windows_web_app" | "azurerm_linux_function_app" | "azurerm_windows_function_app" | "azurerm_linux_web_app_slot" | "azurerm_windows_web_app_slot" => Need::Free,
        "azurerm_storage_account" | "azurerm_key_vault" | "azurerm_log_analytics_workspace" | "azurerm_application_insights" | "azurerm_private_dns_zone" | "azurerm_dns_zone" | "azurerm_function_app_flex_consumption" | "azurerm_cognitive_account" | "azurerm_cognitive_deployment" | "azurerm_logic_app_workflow" | "azurerm_recovery_services_vault" | "azurerm_storage_container" | "azurerm_storage_share" | "azurerm_storage_blob" | "azurerm_virtual_network_peering" | "azurerm_monitor_diagnostic_setting" | "azurerm_snapshot" | "azurerm_consumption_budget_subscription" => Need::Use,
        k if ["azurerm_resource_group", "azurerm_virtual_network", "azurerm_subnet", "azurerm_network_security_group", "azurerm_network_security_rule", "azurerm_network_interface", "azurerm_route_table", "azurerm_route", "azurerm_role_assignment", "azurerm_role_definition", "azurerm_user_assigned_identity", "azurerm_federated_identity_credential", "azurerm_management_group", "azurerm_management_lock", "azurerm_availability_set", "azurerm_application_security_group", "azurerm_private_dns_zone_virtual_network_link", "azurerm_key_vault_access_policy", "azurerm_key_vault_secret", "azurerm_mssql_server", "azurerm_mssql_firewall_rule", "azurerm_monitor_action_group"].contains(&k) || k.ends_with("_association") || k.contains("_policy_assignment") || k.contains("policy_definition") || k.contains("policy_set_definition") || k.starts_with("azurerm_lb_") || k.ends_with("_dns_a_record") || k.ends_with("_dns_cname_record") => Need::Free,
        k if ["azuread_", "random_", "null_", "local_", "tls_", "time_", "terraform_", "archive_", "http"].iter().any(|p| k.starts_with(p)) => Need::Free,
        k if !k.starts_with("azurerm_") && !k.starts_with("azapi_") => Need::Unknown("It isn't something from Azure.".into()),
        k => Need::Unknown(if k.starts_with("azapi_") { "It's written with azapi, which RuneCloud can't price.".into() } else { "RuneCloud doesn't know how this one is charged.".into() }),
    }
}

#[derive(Debug, Clone, Default, PartialEq)] pub struct Line { pub address: String, pub name: String, pub act: Option<Act>, pub was: f64, pub now: f64, pub note: String }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Bill { pub cur: String, pub lines: Vec<Line>, /** Charged by use. */ pub by_use: Vec<(String, String)>, /** No price, and why. */ pub unknown: Vec<(String, String)>, pub free: usize }
impl Bill {
    pub fn change(&self) -> f64 { self.lines.iter().map(|l| l.now - l.was).sum() }
    pub fn whole(&self) -> bool { self.by_use.is_empty() && self.unknown.is_empty() }
    pub fn sum(&self) -> String { let n = self.change(); if self.lines.is_empty() { return if self.whole() { "Nothing in it changes the bill.".into() } else { "Nothing in it has a price RuneCloud can work out.".into() }; } let c = |n| cash(n, &self.cur); format!("About {} a month {}{}", c(n.abs()), if n < 0. { "less" } else { "more" }, if self.whole() { "." } else { ", for the parts that have a fixed price." }) }
    pub fn text(&self) -> String {
        use std::fmt::Write as _; let mut o = String::new(); writeln!(o, "{}", self.sum()).ok(); let sign = |n: f64| format!("{}{}", if n < 0. { "" } else { "+" }, cash(n, &self.cur)); for l in &self.lines { writeln!(o, "- {}: {} a month{}", l.address, sign(l.now - l.was), if l.note.is_empty() { String::new() } else { format!(", {}", l.note) }).ok(); }
        let list = |v: &[(String, String)]| v.iter().map(|x| x.0.as_str()).collect::<Vec<_>>().join(", "); if !self.by_use.is_empty() { writeln!(o, "- Charged by use, so not counted: {}", list(&self.by_use)).ok(); } for (a, w) in &self.unknown { writeln!(o, "- No price for {a}. {w}").ok(); } if !self.lines.is_empty() { writeln!(o, "Azure's public list prices, before any discount you have.").ok(); } o
    }
}
/// Looks prices up, once each.
pub struct Prices { a: ureq::Agent, base: String, had: Mutex<HashMap<String, Result<Vec<Value>, String>>> }
impl Default for Prices { fn default() -> Self { Self::at(PRICES) } }
impl Prices {
    pub fn at(base: &str) -> Self { Self { a: azure::agent(), base: base.into(), had: Mutex::default() } }
    fn ask(&self, filter: &str, cur: &str) -> Result<Vec<Value>, String> {
        let k = format!("{cur} {filter}"); if let Some(r) = self.had.lock().unwrap().get(&k) { return r.clone(); }
        let r = (|| { let mut all = vec![]; let mut url = format!("{}/api/retail/prices?api-version=2023-01-01-preview&currencyCode=%27{cur}%27&$filter={}", self.base, coded(filter)); for _ in 0..20 {
            let mut go = 0; let mut r = loop { let r = self.a.get(&url).call().map_err(|e| format!("Azure's price list couldn't be reached: {e}"))?; let c = r.status().as_u16(); /* It tells people who ask a lot to slow down. */ if !matches!(c, 429 | 500 | 502 | 503 | 504) || go >= 5 { break r; } let told = r.headers().get("retry-after").and_then(|h| h.to_str().ok()?.trim().parse::<u64>().ok()); std::thread::sleep(if self.base == PRICES { std::time::Duration::from_secs(told.unwrap_or(2 << go).clamp(1, 60)) } else { std::time::Duration::from_millis(5) }); go += 1; }; if r.status() != 200 { return Err(format!("Azure's price list answered with error {}.", r.status().as_u16())); } let v: Value = r.body_mut().with_config().limit(50 << 20).read_json().map_err(|_| "Azure's price list made no sense.".to_string())?; all.extend(v["Items"].as_array().ok_or("Azure's price list made no sense.")?.iter().cloned());
            match v["NextPageLink"].as_str().filter(|n| !n.is_empty()) { None => return Ok(all), Some(n) if n.replacen(":443/", "/", 1).starts_with(&format!("{}/", self.base)) => url = n.into(), Some(_) => return Err("Azure's price list went on somewhere else, so it wasn't followed.".into()) }
        } Err("Azure's price list had too many pages.".into()) })();
        if r.is_ok() { self.had.lock().unwrap().insert(k, r.clone()); } r
    }
    /// Asks about many machine sizes and disks together, so a whole migration takes a few questions and not one for each.
    /// What comes back is kept under the question each would have asked by itself.
    pub fn many(&self, sizes: &[&str], disks: &[(&str, f64)], region: &str, cur: &str, say: &dyn Fn(usize, usize)) -> Result<(), String> {
        let mut w: Vec<(&str, String, String)> = sizes.iter().map(|z| ("armSkuName", z.to_string(), every(z, region))).collect(); for (k, gb) in disks { if let Some(p) = disk(k, *gb, region) { w.push(("skuName", p.skus[0].clone(), stored(&p.skus[0], region))); } }
        w.sort(); w.dedup(); w.retain(|x| !self.had.lock().unwrap().contains_key(&format!("{cur} {}", x.2))); let all = w.len(); let mut done = 0;
        for l in w.chunk_by(|a, b| a.0 == b.0).flat_map(|l| l.chunks(12)) {
            say(done, all); let k = l[0].0; let any = l.iter().map(|x| format!("{k} eq '{}'", x.1)).collect::<Vec<_>>().join(" or "); let v = self.ask(&if k == "skuName" { format!("serviceName eq 'Storage' and priceType eq 'Consumption' and ({any}) and armRegionName eq '{region}'") } else { format!("serviceName eq 'Virtual Machines' and ({any}) and armRegionName eq '{region}'") }, cur)?;
            let mut h = self.had.lock().unwrap(); for x in l { h.insert(format!("{cur} {}", x.2), Ok(v.iter().filter(|i| s(i, k) == x.1).cloned().collect())); } done += l.len();
        } Ok(())
    }
    fn part(&self, p: &Part, cur: &str) -> Result<f64, String> {
        let q = |s: &str| format!("'{}'", s.replace('\'', "''")); let mut f = if let (true, [k], Some(r)) = (p.service == "Virtual Machines", &p.skus[..], &p.region) { every(k, r) } else { String::new() }; let whole = !f.is_empty(); if !whole { f = format!("serviceName eq {} and priceType eq 'Consumption'", q(p.service)); let vm = p.service == "Virtual Machines"; if !p.skus.is_empty() { let k = if vm { "armSkuName" } else { "skuName" }; f += &format!(" and ({})", p.skus.iter().map(|x| format!("{k} eq {}", q(x))).collect::<Vec<_>>().join(" or ")); if let Some(r) = &p.region { f += &format!(" and armRegionName eq {}", q(r)); } } else if let Some(m) = &p.meter { f += &format!(" and meterName eq {}", q(m)); } }
        let v = self.ask(&f, cur)?; let ok = |i: &&Value| { let (m, n) = (s(i, "meterName"), s(i, "productName")); i["tierMinimumUnits"].as_f64().unwrap_or(0.) == 0. && s(i, "type") == "Consumption" && !m.contains("Spot") && !m.contains("Low Priority") && p.meter.as_ref().is_none_or(|x| x == m) && match &p.product { Product::Any => true, Product::Is(x) => x == n, Product::Windows(w) => n.ends_with("Windows") == *w && !n.contains("Cloud Services"), Product::Linux(l) => n.ends_with("Linux") == *l } && per(i).is_some() };
        let fits: Vec<&Value> = v.iter().filter(ok).collect(); let there = |r: &str| fits.iter().filter(|i| s(i, "armRegionName") == r).map(|i| i["retailPrice"].as_f64().unwrap_or(0.) * per(i).unwrap_or(0.)).collect::<Vec<_>>(); let mut n = p.region.as_deref().map_or(vec![], there); if n.is_empty() { n = there("Global"); } n.sort_by(f64::total_cmp); n.dedup();
        match n[..] { [x] => Ok(x * p.times), [] => Err(format!("Azure's price list has nothing for {}{}.", p.what, p.region.as_ref().map_or(String::new(), |r| format!(" in {r}")))), _ => Err(format!("Azure's price list has more than one price for {}, so RuneCloud didn't pick.", p.what)) }
    }
    /// A machine that runs all month.
    pub fn machine(&self, size: &str, windows: bool, region: &str, cur: &str) -> Result<f64, String> { self.part(&Part { region: Some(region.into()), skus: vec![size.into()], product: Product::Windows(windows), ..part(size, "Virtual Machines") }, cur) }
    /// A month of one machine, without Windows, when it's paid for ahead: "r1" and "r3" are reservations for one and three
    /// years, "s1" and "s3" savings plans. A reservation's price is for its whole term, though the list calls it hourly.
    pub fn ahead(&self, size: &str, deal: &str, region: &str, cur: &str) -> Result<f64, String> {
        let v = self.ask(&every(size, region), cur)?; let (years, term) = if deal.ends_with('3') { (3., "3 Years") } else { (1., "1 Year") }; let mut n: Vec<f64> = v.iter().filter(|i| { let (m, p) = (s(i, "meterName"), s(i, "productName")); s(i, "armRegionName") == region && !p.ends_with("Windows") && !p.contains("Cloud Services") && !m.contains("Spot") && !m.contains("Low Priority") })
            .filter_map(|i| if deal.starts_with('r') { (s(i, "type") == "Reservation" && s(i, "reservationTerm") == term).then(|| i["retailPrice"].as_f64().map(|p| p / years / 12.))? } else { if s(i, "type") != "Consumption" { return None; } i["savingsPlan"].as_array()?.iter().find(|x| s(x, "term") == term)?["retailPrice"].as_f64().map(|p| p * HOURS) }).filter(|p| *p > 0.).collect();
        n.sort_by(f64::total_cmp); n.dedup(); match n[..] { [x] => Ok(x), [] => Err(format!("Azure's price list has no {} for {size} in {region}.", if deal.starts_with('r') { "reservation" } else { "savings plan" })), _ => Err(format!("Azure's price list has more than one price for {size} paid ahead, so RuneCloud didn't pick.")) }
    }
    /// Something with one meter that runs all month.
    pub fn meter(&self, service: &'static str, meter: &str, region: &str, cur: &str) -> Result<f64, String> { self.part(&Part { region: Some(region.into()), meter: Some(meter.into()), ..part(meter, service) }, cur) }
    pub fn disk(&self, kind: &str, gb: f64, region: &str, cur: &str) -> Result<f64, String> { self.part(&disk(kind, gb, region).ok_or(format!("RuneCloud can't price {kind} disks of {gb:.0} GB."))?, cur) }
    /// The price a month, or why there isn't one.
    fn side(&self, n: &Need, cur: &str) -> Side { match n { Need::Nothing | Need::Free => Side::Cost(0., String::new(), ""), Need::Use => Side::Use, Need::Unknown(w) => Side::No(w.clone()), Need::Parts(p, note) => { let mut t = 0.; for x in p { match self.part(x, cur) { Ok(n) => t += n, Err(e) => return Side::No(e) } } let l: Vec<&str> = p.iter().map(|x| x.what.as_str()).collect(); let w = match &l[..] { [a @ .., b] if a.len() > 1 => format!("{} and {b}", a.join(", ")), _ => l.join(" and ") }; Side::Cost(t, w, note) } } }
    pub fn bill(&self, p: &Plan, cur: &str) -> Bill {
        let mut b = Bill { cur: cur.into(), ..Default::default() };
        for i in &p.items {
            let me = |w: &str| (i.address.clone(), w.to_string()); if matches!(i.act, Act::Forget | Act::Move | Act::Import | Act::Read) { continue; } if i.act == Act::Unknown { b.unknown.push(me("RuneCloud doesn't know what the plan does to it.")); continue; } if i.needs.0 == i.needs.1 { match &i.needs.1 { Need::Unknown(w) if !i.noise => b.unknown.push(me(w)), _ => b.free += 1 } continue; }
            match (self.side(&i.needs.0, cur), self.side(&i.needs.1, cur)) { (Side::No(w), _) | (_, Side::No(w)) => b.unknown.push(me(&w)), (Side::Use, _) | (_, Side::Use) => b.by_use.push(me("")), (Side::Cost(x, a, m), Side::Cost(y, c, n)) => if x == y { b.free += 1 } else { b.lines.push(Line { address: i.address.clone(), name: i.name.clone(), act: Some(i.act), was: x, now: y, note: { let (w, n) = if y == 0. { (a, m) } else if x == 0. || a == c { (c, n) } else { (format!("from {a} to {c}"), n) }; if n.is_empty() { w } else { format!("{w}, {n}") } } }) } }
        }
        b.lines.sort_by(|x, y| (y.now - y.was).abs().total_cmp(&(x.now - x.was).abs())); b
    }
}
/// Every price of one machine size in one region, so it's asked about once however it's paid for.
fn every(size: &str, region: &str) -> String { let q = |s: &str| s.replace('\'', "''"); format!("serviceName eq 'Virtual Machines' and armSkuName eq '{}' and armRegionName eq '{}'", q(size), q(region)) }
/// The same for one kind of disk, as `part` asks it.
fn stored(sku: &str, region: &str) -> String { format!("serviceName eq 'Storage' and priceType eq 'Consumption' and (skuName eq '{sku}') and armRegionName eq '{region}'") }
/// Whether this is the price list saying there's no such price, and not a price that couldn't be fetched.
pub fn none_such(e: &str) -> bool { e.starts_with("Azure's price list has no ") }
enum Side { Cost(f64, String, &'static str), Use, No(String) }
/// How many of these a month has. None if it isn't charged by time.
fn per(i: &Value) -> Option<f64> { match s(i, "unitOfMeasure") { "1 Hour" | "1/Hour" => Some(HOURS), "1/Day" | "1 Day" => Some(HOURS / 24.), "1/Month" | "1 Month" => Some(1.), /* Only storage that's charged for as much as it may hold gets this far. */ "1 GB/Month" if s(i, "serviceName").starts_with("SQL ") && s(i, "meterName").ends_with("Data Stored") => Some(1.), _ => None } }
fn coded(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
