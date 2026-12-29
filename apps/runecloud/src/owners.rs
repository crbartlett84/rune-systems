//! Who looks after what: said by hand, or read from tags, the closest answer first.
use crate::inventory::{Inventory, Thing};
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub type Said = BTreeMap<String, String>;
/// Tags people use for this. Capitals, dashes and spaces don't matter.
pub const TAGS: [&str; 12] = ["owner", "ownedby", "owneremail", "resourceowner", "technicalowner", "serviceowner", "applicationowner", "appowner", "businessowner", "contact", "technicalcontact", "supportcontact"];
#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum From { Said, Tag, GroupSaid, GroupTag, SubSaid }
impl From { pub fn word(self) -> &'static str { match self { From::Said => "Set by hand", From::Tag => "From its tag", From::GroupSaid => "Set on its resource group", From::GroupTag => "From its resource group's tag", From::SubSaid => "Set on its subscription" } } }
fn squash(s: &str) -> String { s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect() }
fn tag(x: &Thing) -> Option<&str> { TAGS.iter().find_map(|t| x.tags.iter().find(|(k, v)| squash(k) == *t && !v.trim().is_empty() && !["tbd", "none", "unknown", "na", "todo"].contains(&squash(v).as_str()))).map(|x| x.1.trim()) }
pub struct Owners<'a> { said: &'a Said, groups: HashMap<&'a str, &'a Thing> }
impl<'a> Owners<'a> {
    pub fn new(v: &'a Inventory, said: &'a Said) -> Self { Self { said, groups: v.groups.iter().map(|g| (g.id.as_str(), g)).collect() } }
    pub fn of(&self, x: &'a Thing) -> Option<(&'a str, From)> { let said = |id: &str| self.said.get(id).map(String::as_str); let g = crate::inventory::top(&x.id).and_then(|t| t.1).unwrap_or_default(); if g == x.id { return self.group(x); } said(&x.id).map(|o| (o, From::Said)).or_else(|| tag(x).map(|o| (o, From::Tag))).or_else(|| said(&g).map(|o| (o, From::GroupSaid))).or_else(|| self.groups.get(g.as_str()).and_then(|g| tag(g)).map(|o| (o, From::GroupTag))).or_else(|| said(&format!("/subscriptions/{}", x.sub)).map(|o| (o, From::SubSaid))) }
    fn group(&self, g: &'a Thing) -> Option<(&'a str, From)> { let said = |id: &str| self.said.get(id).map(String::as_str); said(&g.id).map(|o| (o, From::GroupSaid)).or_else(|| tag(g).map(|o| (o, From::GroupTag))).or_else(|| said(&format!("/subscriptions/{}", g.sub)).map(|o| (o, From::SubSaid))) }
}
#[derive(Debug, Clone, PartialEq)] pub struct Row { pub id: String, pub name: String, pub sub: String, pub things: usize, pub owner: Option<(String, From)>, /** Others named inside it. */ pub also: Vec<String>, /** Things in it with nobody. */ pub bare: usize }
/// Each resource group and who has it. The ones with nobody come first.
pub fn rows(v: &Inventory, said: &Said) -> Vec<Row> {
    let o = Owners::new(v, said); let mut inside: HashMap<String, Vec<&Thing>> = HashMap::new(); for x in &v.things { if let Some(g) = crate::inventory::top(&x.id).and_then(|t| t.1) { inside.entry(g).or_default().push(x); } }
    let mut r: Vec<Row> = v.groups.iter().map(|g| { let own = o.group(g).map(|(n, f)| (n.to_string(), f)); let t = inside.get(&g.id).map_or(&[][..], |t| t); let mut also = BTreeSet::new(); let mut bare = 0; for x in t { match o.of(x) { None => bare += 1, Some((n, _)) => if own.as_ref().is_none_or(|w| !w.0.eq_ignore_ascii_case(n)) { also.insert(n.to_string()); } } } Row { id: g.id.clone(), name: g.name.clone(), sub: g.sub.clone(), things: t.len(), owner: own, also: also.into_iter().collect(), bare } }).collect();
    r.sort_by(|a, b| (a.bare == 0, b.bare, &a.name).cmp(&(b.bare == 0, a.bare, &b.name))); r
}
#[cfg(test)] mod tests {
    use super::*;
    #[test] fn closest_first() {
        let s = "11111111-aaaa-4000-8000-000000000001"; let g = format!("/subscriptions/{s}/resourcegroups/g"); let t = |id: String, k: &str, v: &str| Thing { id, sub: s.into(), name: "x".into(), tags: if k.is_empty() { Default::default() } else { [(k.to_string(), v.to_string())].into() }, ..Default::default() }; let mut v = Inventory { groups: vec![t(g.clone(), "Technical-Owner", "net team")], things: vec![t(format!("{g}/providers/a/b/one"), "owner_email", "a@x"), t(format!("{g}/providers/a/b/two"), "Owner", "TBD")], ..Default::default() }; let mut said = Said::new();
        let of = |v: &Inventory, said: &Said, i: usize| Owners::new(v, said).of(&v.things[i]).map(|o| (o.0.to_string(), o.1)); assert_eq!(of(&v, &said, 0), Some(("a@x".into(), From::Tag))); assert_eq!(of(&v, &said, 1), Some(("net team".into(), From::GroupTag))); said.insert(g.clone(), "ops".into()); assert_eq!(of(&v, &said, 1), Some(("ops".into(), From::GroupSaid))); assert_eq!(of(&v, &said, 0).unwrap().1, From::Tag); said.insert(v.things[0].id.clone(), "me".into()); assert_eq!(of(&v, &said, 0), Some(("me".into(), From::Said)));
        let r = rows(&v, &said); assert_eq!((r[0].owner.as_ref().unwrap().0.as_str(), r[0].also.clone(), r[0].bare), ("ops", vec!["me".to_string()], 0)); v.groups[0].tags.clear(); said.clear(); assert_eq!(rows(&v, &said)[0].bare, 1); said.insert(format!("/subscriptions/{s}"), "sub owner".into()); assert_eq!(rows(&v, &said)[0].bare, 0);
    }
}
