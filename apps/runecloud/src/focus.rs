//! One part of Azure to look at, and the small things that belong to a bigger one.
//!
//! A focus only changes what's shown. Nothing is read less, checked less or changed because of it.
use crate::{costs::Costs, drift::Drift, inventory::{Inventory, Thing}, safety::Group, snaps::{Diff, Moved}};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap, HashSet};

/// Whole subscriptions, resource groups, and anything with one of these tags.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Focus { pub name: String, pub subs: Vec<String>, pub groups: Vec<String>, pub tags: Vec<(String, String)> }
impl Focus { pub fn empty(&self) -> bool { self.subs.is_empty() && self.groups.is_empty() && self.tags.is_empty() } }

/// A focus, worked out against what's there now.
#[derive(Debug, Clone, Default)] pub struct Lens { pub on: bool, pub name: String, heads: HashSet<String>, above: HashSet<String>, subs: HashSet<String> }
fn ups(id: &str) -> impl Iterator<Item = &str> { id.char_indices().filter(|(k, c)| *c == '/' && *k > 0).map(|(k, _)| &id[..k]).chain(std::iter::once(id)) }
impl Lens {
    pub fn new(f: Option<&Focus>, v: &Inventory) -> Self {
        let Some(f) = f else { return Self::default() }; let subs: HashSet<String> = f.subs.iter().map(|s| s.to_lowercase()).collect(); let mut heads: HashSet<String> = subs.iter().map(|s| format!("/subscriptions/{s}")).chain(f.groups.iter().map(|g| g.to_lowercase())).collect();
        if !f.tags.is_empty() { for x in v.groups.iter().chain(&v.things) { if f.tags.iter().any(|(k, t)| x.tags.iter().any(|(a, b)| a.eq_ignore_ascii_case(k) && b.trim().eq_ignore_ascii_case(t.trim()))) { heads.insert(x.id.to_lowercase()); } } }
        let above = heads.iter().flat_map(|h| ups(h).map(String::from).collect::<Vec<_>>()).collect(); Self { on: true, name: f.name.clone(), heads, above, subs }
    }
    /// It's part of the focus.
    pub fn holds(&self, id: &str) -> bool { if !self.on { return true; } let l = id.to_lowercase(); ups(&l).any(|p| self.heads.contains(p)) }
    /// It's part of it, or something above it that says something about it, or nobody can tell. Used where leaving it out could hide a problem.
    pub fn touches(&self, id: &str) -> bool { if !self.on || !id.starts_with("/subscriptions/") { return true; } self.holds(id) || self.above.contains(&id.to_lowercase()) }
    /// Some of this subscription is in it.
    pub fn sub(&self, sub: &str) -> bool { !self.on || self.above.contains(&format!("/subscriptions/{}", sub.to_lowercase())) }
    /// All of this subscription is in it.
    pub fn all_of(&self, sub: &str) -> bool { !self.on || self.subs.contains(&sub.to_lowercase()) }
    /// It's made of whole subscriptions, so what's only known for each of those is right for it too.
    pub fn whole(&self) -> bool { !self.on || self.heads.iter().all(|h| ups(h).any(|p| p.strip_prefix("/subscriptions/").is_some_and(|s| self.subs.contains(s)))) }
    pub fn count(&self, v: &Inventory) -> usize { v.things.iter().filter(|x| self.holds(&x.id)).count() }
    /// The costs of it. Days and budgets are only known for a subscription, so they stay only if it has all of one.
    pub fn costs(&self, c: &Costs) -> Costs { let mut o = c.clone(); if !self.on { return o; } o.rows.retain(|r| if r.id.starts_with('/') { self.holds(&r.id) } else { self.all_of(&r.sub) }); let whole = self.whole(); o.days.retain(|d| whole && self.all_of(&d.sub)); o.budgets.retain(|b| self.all_of(&b.sub)); o.reads.retain(|r| r.sub.is_empty() || self.sub(&r.sub)); o }
    pub fn drift(&self, d: &Drift) -> Drift { let mut o = d.clone(); if self.on { o.hand.retain(|x| self.holds(&x.id)); o.gone.retain(|x| self.holds(&x.id)); o.loose.retain(|x| self.holds(&x.id)); o.elsewhere.retain(|x| self.holds(&x.id)); } o }
    /// Findings about it. Ones about no resource at all stay, because they count everywhere.
    pub fn safety(&self, l: &[Group]) -> Vec<Group> { l.iter().filter_map(|g| { let mut g = g.clone(); if self.on { g.items.retain(|i| self.touches(&i.id)); if g.items.is_empty() { return None; } g.turn = g.items.iter().map(|i| i.turn).min().unwrap_or(g.turn); } Some(g) }).collect() }
    pub fn diff(&self, d: &Diff) -> Diff { let mut o = d.clone(); if self.on { for l in [&mut o.new, &mut o.gone, &mut o.changed, &mut o.shown, &mut o.hidden] { l.retain(|m: &Moved| self.holds(&m.id)); } } o }
}

/// What the small things in the list belong to: network cards, disks and extensions to their machine, and what Azure made by itself to what it made it for.
pub fn folds(v: &Inventory) -> HashMap<String, String> {
    let at: HashMap<&str, &Thing> = v.things.iter().map(|x| (x.id.as_str(), x)).collect(); let made: HashMap<&str, String> = v.groups.iter().filter(|g| !g.by.is_empty()).map(|g| (g.id.as_str(), g.by.to_lowercase())).collect(); let mut o: HashMap<String, String> = HashMap::new();
    for x in &v.things {
        let s = |p: &serde_json::Value| p.as_str().map(str::to_lowercase); let p = &x.props; let to = match x.kind.as_str() {
            "microsoft.network/networkinterfaces" => s(&p["virtualMachine"]["id"]).or_else(|| s(&p["privateEndpoint"]["id"])), "microsoft.compute/disks" => (!x.by.is_empty()).then(|| x.by.to_lowercase()), "microsoft.compute/virtualmachines/extensions" | "microsoft.compute/virtualmachines/runcommands" => x.id.rsplitn(3, '/').nth(2).map(String::from),
            // What's in front of the setting an address is used by is the thing that uses it.
            "microsoft.network/publicipaddresses" => s(&p["ipConfiguration"]["id"]).and_then(|i| i.split("/ipconfigurations/").next().map(String::from)), _ => None };
        let to = to.filter(|t| at.contains_key(t.as_str())).or_else(|| ups(&x.id).find_map(|u| made.get(u)).filter(|t| at.contains_key(t.as_str())).cloned()); if let Some(t) = to.filter(|t| *t != x.id) { o.insert(x.id.clone(), t); }
    }
    // An address belongs to the machine, not to the network card in between. A circle belongs to nothing.
    let keys: Vec<String> = o.keys().cloned().collect(); let mut done = HashMap::new(); for k in keys { let mut t = o[&k].clone(); let mut n = 0; while let Some(u) = o.get(&t) { t = u.clone(); n += 1; if n > 8 { break; } } if n <= 8 && t != k { done.insert(k, t); } } done
}

/// Tags and their values, the most used first, for picking from.
pub fn tags(v: &Inventory) -> Vec<((String, String), usize)> { let mut m: BTreeMap<(String, String), (String, String, usize)> = BTreeMap::new(); for x in v.things.iter().chain(&v.groups) { for (k, t) in &x.tags { if k.starts_with("hidden-") || t.is_empty() || t.len() > 60 { continue; } m.entry((k.to_lowercase(), t.to_lowercase())).or_insert((k.clone(), t.clone(), 0)).2 += 1; } } let mut o: Vec<_> = m.into_values().map(|(k, t, n)| ((k, t), n)).collect(); o.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0))); o }

#[cfg(test)] mod tests {
    use super::*; use serde_json::json;
    const S: &str = "/subscriptions/11111111-0000-4000-8000-000000000001"; const T: &str = "/subscriptions/11111111-0000-4000-8000-000000000002";
    fn thing(id: String, kind: &str, props: serde_json::Value) -> Thing { Thing { name: id.rsplit('/').next().unwrap().into(), sub: id.split('/').nth(2).unwrap().into(), id, kind: kind.into(), props, ..Default::default() } }
    #[test] fn a_focus_holds_what_is_in_it_and_nothing_next_to_it() {
        let mut v = Inventory::default(); let mut a = thing(format!("{S}/resourcegroups/rg-app/providers/microsoft.compute/virtualmachines/vm1"), "microsoft.compute/virtualmachines", json!({})); a.tags.insert("Project".into(), "JDE ".into()); v.things = vec![a, thing(format!("{S}/resourcegroups/rg-app-two/providers/microsoft.compute/virtualmachines/vm2"), "microsoft.compute/virtualmachines", json!({})), thing(format!("{T}/resourcegroups/rg-x/providers/microsoft.compute/virtualmachines/vm3"), "microsoft.compute/virtualmachines", json!({}))];
        let none = Lens::new(None, &v); assert!(none.holds("anything") && none.whole() && none.count(&v) == 3);
        let g = Lens::new(Some(&Focus { groups: vec![format!("{S}/resourceGroups/RG-APP")], ..Default::default() }), &v); assert!(g.holds(&v.things[0].id) && !g.holds(&v.things[1].id) && !g.holds(&v.things[2].id)); assert!(g.touches(S) && !g.touches(T) && g.touches("App registrations") && g.sub(&v.things[0].sub) && !g.all_of(&v.things[0].sub) && !g.whole());
        let t = Lens::new(Some(&Focus { tags: vec![("project".into(), "jde".into())], ..Default::default() }), &v); assert_eq!(t.count(&v), 1); let s = Lens::new(Some(&Focus { subs: vec![v.things[2].sub.clone()], ..Default::default() }), &v); assert!(s.whole() && s.count(&v) == 1 && s.holds(&format!("{T}/resourcegroups/new")));
        let c = Costs { rows: vec![crate::costs::Cost { sub: v.things[0].sub.clone(), id: v.things[0].id.clone(), money: 5., ..Default::default() }, crate::costs::Cost { sub: v.things[0].sub.clone(), id: String::new(), money: 7., ..Default::default() }], days: vec![crate::costs::Day { sub: v.things[0].sub.clone(), money: 1., ..Default::default() }], ..Default::default() }; let n = g.costs(&c); assert!(n.rows.len() == 1 && n.days.is_empty()); assert_eq!(none.costs(&c), c);
    }
    #[test] fn small_things_go_under_the_big_one() {
        let vm = format!("{S}/resourcegroups/rg/providers/microsoft.compute/virtualmachines/vm1"); let nic = format!("{S}/resourcegroups/rg/providers/microsoft.network/networkinterfaces/nic1"); let mut disk = thing(format!("{S}/resourcegroups/rg/providers/microsoft.compute/disks/d1"), "microsoft.compute/disks", json!({})); disk.by = vm.to_uppercase(); let loose = thing(format!("{S}/resourcegroups/rg/providers/microsoft.compute/disks/d2"), "microsoft.compute/disks", json!({}));
        let aks = format!("{S}/resourcegroups/rg/providers/microsoft.containerservice/managedclusters/k1"); let own = format!("{S}/resourcegroups/mc_k1"); let v = Inventory { things: vec![thing(vm.clone(), "microsoft.compute/virtualmachines", json!({})), thing(nic.clone(), "microsoft.network/networkinterfaces", json!({ "virtualMachine": { "id": vm.to_uppercase() } })), thing(format!("{S}/resourcegroups/rg/providers/microsoft.network/publicipaddresses/p1"), "microsoft.network/publicipaddresses", json!({ "ipConfiguration": { "id": format!("{nic}/ipConfigurations/a") } })), disk, loose, thing(format!("{vm}/extensions/e1"), "microsoft.compute/virtualmachines/extensions", json!({})), thing(aks.clone(), "microsoft.containerservice/managedclusters", json!({})), thing(format!("{own}/providers/microsoft.network/loadbalancers/lb"), "microsoft.network/loadbalancers", json!({}))], groups: vec![Thing { id: own, by: aks.clone(), ..Default::default() }], ..Default::default() };
        let f = folds(&v); assert_eq!(f.len(), 5, "{f:?}"); assert_eq!(f.values().filter(|t| **t == vm).count(), 4); assert_eq!(f[&v.things[7].id], aks); assert!(!f.contains_key(&v.things[4].id));
        // A card whose machine can't be seen stays in the list.
        let v = Inventory { things: vec![v.things[1].clone()], ..Default::default() }; assert!(folds(&v).is_empty());
    }
}
