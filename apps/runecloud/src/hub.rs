//! Virtual WAN hubs: which networks and sites each one joins, and where it sends what comes in.
//! Each joined network goes by one of the hub's route tables. What's in a table comes from the joinings that spread to it,
//! from routes someone wrote in it, or from a routing intent, which puts the hub's firewall in the way of everything.
use crate::{grid::{Cidr, arr, list, low, t, tail}, inventory::Inventory};
use std::collections::HashMap;

/// Where a hub sends something next.
#[derive(Debug, Clone, PartialEq)] pub enum Next { /** A network, by its place in the list. */ Net(usize), /** A hub's site, by both their places. */ Site(usize, usize), Fire(usize), /** Something whose rules or routes can't be known. */ Other(String) }
#[derive(Debug, Clone, PartialEq)] pub struct Lane { pub range: Cidr, pub next: Next }
/// Which tables something tells about itself.
#[derive(Debug, Clone, Default, PartialEq)] struct Spread { ids: Vec<String>, labels: Vec<String> }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Join { pub name: String, pub net: Option<usize>, pub to: String, pub table: String, spread: Spread, /** It takes the hub's way out to the internet. */ pub out: bool, fixed: Vec<(Cidr, String)>, pub ok: bool }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Table { pub id: String, pub name: String, pub labels: Vec<String>, pub routes: Vec<(String, Vec<String>, String)> }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Branch { pub name: String, pub ranges: Vec<Cidr>, pub state: String, spread: Spread }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Hub { pub id: String, pub name: String, wan: String, pub net: usize, pub range: Option<Cidr>, pub fire: Option<usize>, pub joins: Vec<Join>, pub tables: Vec<Table>, pub sites: Vec<Branch>, /** Everything private, and everything else, goes to this first. */ pub private: Option<String>, pub internet: Option<String>, /** Why it can't be followed, if it can't. */ pub murk: Option<String>, /** It hears of addresses in ways that don't show here. */ pub learns: bool }

fn spread(v: &serde_json::Value) -> Spread { let p = &v["propagatedRouteTables"]; let mut s = Spread { ids: arr(&p["ids"]).filter_map(|i| low(&i["id"])).collect(), labels: arr(&p["labels"]).filter_map(low).collect() }; if s.ids.is_empty() && s.labels.is_empty() { s.labels.push("default".into()); } s }
impl Spread { fn to(&self, x: &Table, same: bool) -> bool { self.ids.contains(&x.id) || self.labels.iter().any(|l| x.labels.contains(l)) || same && self.labels.iter().any(|l| l == "default") && x.name.eq_ignore_ascii_case("defaultRouteTable") } }

/// `at` finds a network by its ID, `fires` an Azure Firewall by its own.
pub fn read(v: &Inventory, at: &HashMap<String, usize>, fires: &HashMap<String, usize>) -> Vec<Hub> {
    let of = |k: &'static str| v.things.iter().filter(move |x| x.kind == k); let mut l = vec![];
    for x in of("microsoft.network/virtualhubs") {
        // A route server is a hub to Azure too, but has no Virtual WAN.
        let p = &x.props; let Some(wan) = low(&p["virtualWan"]["id"]) else { continue }; let mut h = Hub { id: x.id.clone(), name: x.name.clone(), wan, range: p["addressPrefix"].as_str().and_then(Cidr::parse), fire: low(&p["azureFirewall"]["id"]).and_then(|i| fires.get(&i).copied()), ..Default::default() };
        let whole = ["runecloudJoins", "runecloudTables", "runecloudIntent"].iter().all(|k| p[*k].is_array()); let state = t(&p["routingState"]); h.murk = if !whole { Some(format!("You can't see how the Virtual WAN hub {} routes. Check Blind spots.", h.name)) } else if !state.is_empty() && !state.eq_ignore_ascii_case("provisioned") { Some(format!("The Virtual WAN hub {}'s routing isn't working. Azure says \"{state}\".", h.name)) } else { None };
        for j in arr(&p["runecloudJoins"]) { let q = &j["properties"]; let r = &q["routingConfiguration"]; let id = low(&q["remoteVirtualNetwork"]["id"]).unwrap_or_default(); let ok = q["provisioningState"].as_str().is_none_or(|s| s.eq_ignore_ascii_case("succeeded")); h.joins.push(Join { name: t(&j["name"]), net: at.get(&id).copied(), to: tail(&t(&q["remoteVirtualNetwork"]["id"])).into(), table: low(&r["associatedRouteTable"]["id"]).unwrap_or_else(|| format!("{}/hubroutetables/defaultroutetable", h.id)), spread: spread(r), out: q["enableInternetSecurity"] == true, fixed: arr(&r["vnetRoutes"]["staticRoutes"]).flat_map(|s| list(&s["addressPrefixes"]).into_iter().map(|c| (c, t(&s["nextHopIpAddress"])))).collect(), ok }); if arr(&r["inboundRouteMap"]).next().is_some() || !r["inboundRouteMap"]["id"].is_null() || !r["outboundRouteMap"]["id"].is_null() { h.murk.get_or_insert(format!("The Virtual WAN hub {} has a route map, which changes its routes, and RuneCloud can't tell how.", h.name)); } }
        for r in arr(&p["runecloudTables"]) { let q = &r["properties"]; h.tables.push(Table { id: low(&r["id"]).unwrap_or_default(), name: t(&r["name"]), labels: arr(&q["labels"]).filter_map(low).collect(), routes: arr(&q["routes"]).map(|r| (t(&r["name"]), arr(&r["destinations"]).map(t).collect(), t(&r["nextHop"]))).collect() }); }
        for i in arr(&p["runecloudIntent"]) { for r in arr(&i["properties"]["routingPolicies"]) { let to = t(&r["nextHop"]).to_lowercase(); for d in arr(&r["destinations"]).map(t) { if d.eq_ignore_ascii_case("internet") { h.internet = Some(to.clone()); } else { h.private = Some(to.clone()); } } } }
        if let Some(f) = h.private.as_ref().and_then(|p| fires.get(p)) { h.fire = Some(*f); } l.push(h);
    }
    let whose = |l: &[Hub], p: &serde_json::Value| low(&p["virtualHub"]["id"]).and_then(|i| l.iter().position(|h| h.id == i)); for x in of("microsoft.network/vpngateways") { let Some(n) = whose(&l, &x.props) else { continue }; for c in arr(&x.props["connections"]) { let q = &c["properties"]; let id = low(&q["remoteVpnSite"]["id"]).unwrap_or_default(); let site = v.things.iter().find(|t| t.id == id); if site.is_none() || q["enableBgp"] == true { l[n].learns = true; } l[n].sites.push(Branch { name: site.map_or(tail(&id).into(), |s| s.name.clone()), ranges: site.map_or(vec![], |s| list(&s.props["addressSpace"]["addressPrefixes"])), state: t(&q["connectionStatus"]), spread: spread(&q["routingConfiguration"]) }); } }
    for k in ["microsoft.network/expressroutegateways", "microsoft.network/p2svpngateways", "microsoft.network/networkvirtualappliances"] { for x in of(k) { if let Some(n) = whose(&l, &x.props).filter(|_| !fires.contains_key(&x.id)) { l[n].learns = true; } } } l
}

impl Hub {
    /// They're in one Virtual WAN, so they find each other by themselves.
    pub fn same(&self, o: &Hub) -> bool { self.wan == o.wan }
    pub fn join(&self, net: usize) -> Option<&Join> { self.joins.iter().find(|j| j.net == Some(net)) }
    pub fn table(&self, j: &Join) -> Option<&Table> { self.tables.iter().find(|t| t.id == j.table) }
}
fn next(id: &str, fires: &HashMap<String, usize>, hubs: &[Hub]) -> Next { let id = id.to_lowercase(); if let Some(f) = fires.get(&id) { return Next::Fire(*f); } if let Some(j) = hubs.iter().flat_map(|h| h.joins.iter().map(move |j| (h, j))).find(|(h, j)| id == format!("{}/hubvirtualnetworkconnections/{}", h.id, j.name.to_lowercase())) && let Some(n) = j.1.net { return Next::Net(n); } Next::Other(tail(&id).into()) }
/// What a joined network is told by its hub. Routes someone wrote come first, since they win over ones that spread.
pub fn lanes(hubs: &[Hub], n: usize, j: &Join, fires: &HashMap<String, usize>, ranges: &dyn Fn(usize) -> Vec<Cidr>) -> Vec<Lane> {
    let h = &hubs[n]; let mut o = vec![]; let Some(x) = h.table(j) else { return o }; let zero = Cidr::all(false); /* Virtual WAN only carries IPv4. */ let ranges = |n: usize| ranges(n).into_iter().filter(|r| !r.six()).collect::<Vec<_>>();
    if let Some(p) = &h.private { let to = next(p, fires, hubs); for r in ["10.0.0.0/8", "172.16.0.0/12", "192.168.0.0/16"] { o.push(Lane { range: Cidr::parse(r).unwrap(), next: to.clone() }); } }
    if j.out && let Some(p) = &h.internet { o.push(Lane { range: zero, next: next(p, fires, hubs) }); }
    for (_, l, hop) in &x.routes { for d in l { if let Some(c) = Cidr::parse(d) { if c.bits == 0 && !j.out || h.private.is_some() && c.bits > 0 && c.private() { continue; } o.push(Lane { range: c, next: next(hop, fires, hubs) }); } } }
    if h.private.is_some() { return o; }
    for (m, k) in hubs.iter().enumerate().filter(|(_, k)| k.wan == h.wan) { for q in k.joins.iter().filter(|q| q.spread.to(x, m == n) && q.ok) { let Some(net) = q.net else { continue }; o.extend(ranges(net).into_iter().map(|range| Lane { range, next: Next::Net(net) })); o.extend(q.fixed.iter().filter(|f| f.0.bits > 0).map(|(range, ip)| Lane { range: *range, next: Next::Other(format!("{ip} in {}", q.to)) })); } for (i, b) in k.sites.iter().enumerate().filter(|(_, b)| b.spread.to(x, m == n)) { o.extend(b.ranges.iter().map(|range| Lane { range: *range, next: Next::Site(m, i) })); } } o
}
/// Where an address is, for something that knows every route the Virtual WAN has.
pub fn land(hubs: &[Hub], n: usize, b: Cidr, ranges: &dyn Fn(usize) -> Vec<Cidr>) -> Option<(usize, Next)> { let wan = &hubs[n].wan; let mut l: Vec<(u8, usize, Next)> = vec![]; for (m, k) in hubs.iter().enumerate().filter(|(_, k)| k.wan == *wan) { for j in &k.joins { if let Some(net) = j.net { l.extend(ranges(net).into_iter().filter(|r| r.has(b)).map(|r| (r.bits, m, Next::Net(net)))); l.extend(j.fixed.iter().filter(|f| f.0.has(b)).map(|f| (f.0.bits, m, Next::Other(format!("{} in {}", f.1, j.to))))); } } for (i, s) in k.sites.iter().enumerate() { l.extend(s.ranges.iter().filter(|r| r.has(b)).map(|r| (r.bits, m, Next::Site(m, i)))); } } l.into_iter().max_by_key(|x| x.0).map(|x| (x.1, x.2)) }
