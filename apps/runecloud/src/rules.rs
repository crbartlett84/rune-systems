//! The house rules a plan is checked against. They live in a file, so each place has its own.
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)] #[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub name: String,
    /// Ports that may be opened to traffic coming in, from anywhere. Without it, only the internet is held to 80 and 443.
    #[serde(skip_serializing_if = "Option::is_none")] pub inbound_ports: Option<Vec<u16>>,
    /// Regions things may be made in. Empty allows any.
    pub regions: Vec<String>,
    /// Networks must sit inside these. Empty allows any.
    pub address_space: Vec<String>,
    /// How each kind of thing must be named, where * is anything.
    pub names: BTreeMap<String, Vec<String>>,
    /// Which blocks of addresses are for what. Empty leaves it to what's set on the Network page.
    #[serde(skip_serializing_if = "Vec::is_empty")] pub address_plan: Vec<crate::scheme::Area>,
    /// The tag that says which part of the business pays. Empty lets RuneCloud pick the one that's used most.
    #[serde(skip_serializing_if = "String::is_empty")] pub unit_tag: String,
    /// Kinds that hold something you can't get back by running Terraform again.
    pub precious: Vec<String>,
}
impl Default for Rules {
    fn default() -> Self {
        let s = |a: &[&str]| a.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        Self { name: "Built-in rules".into(), inbound_ports: None, regions: vec![], address_space: vec![], address_plan: vec![], unit_tag: String::new(), names: BTreeMap::new(), precious: s(&["azurerm_storage_account", "azurerm_storage_container", "azurerm_storage_share", "azurerm_key_vault", "azurerm_key_vault_key", "azurerm_key_vault_secret", "azurerm_key_vault_certificate", "azurerm_mssql_server", "azurerm_mssql_database", "azurerm_mssql_managed_instance", "azurerm_mssql_managed_database", "azurerm_postgresql_flexible_server", "azurerm_mysql_flexible_server", "azurerm_cosmosdb_account", "azurerm_managed_disk", "azurerm_linux_virtual_machine", "azurerm_windows_virtual_machine", "azurerm_virtual_machine", "azurerm_recovery_services_vault", "azurerm_log_analytics_workspace", "azurerm_resource_group", "azurerm_subscription", "azurerm_virtual_network", "azurerm_virtual_hub", "azurerm_virtual_wan", "azurerm_vpn_gateway", "azurerm_express_route_circuit", "azurerm_firewall", "azurerm_private_dns_zone", "azurerm_cognitive_account", "azurerm_netapp_volume"]) }
    }
}
impl Rules {
    /// Something to start from, with the parts people usually change.
    pub fn starter() -> String { serde_json::to_string_pretty(&Self { name: "Our rules".into(), inbound_ports: Some(vec![443]), names: [("azurerm_resource_group", "rg-*"), ("azurerm_virtual_network", "vnet-*"), ("azurerm_key_vault", "kv-*")].map(|(k, n)| (k.to_string(), vec![n.to_string()])).into(), ..Self::default() }).unwrap_or_default() }
    pub fn read(p: &std::path::Path) -> Result<Self, String> { let b = std::fs::read(p).map_err(|e| format!("The rules file couldn't be read: {e}"))?; let r: Self = serde_json::from_slice(&b).map_err(|e| format!("The rules file has a mistake in it: {e}"))?; for a in &r.address_space { if Block::read(a).is_none() { return Err(format!("The rules file has a mistake in it: {a} isn't an address range.")); } } if let Some(e) = crate::scheme::faults(&r.address_plan).into_iter().next() { return Err(format!("The rules file has a mistake in its address plan: {e}")); } Ok(r) } }

/// `*` stands for anything, the rest has to match. Capitals don't count.
pub fn fits(pattern: &str, s: &str) -> bool {
    let (p, s) = (pattern.to_lowercase(), s.to_lowercase()); let parts: Vec<&str> = p.split('*').collect(); if parts.len() == 1 { return p == s; }
    let Some(mut rest) = s.strip_prefix(parts[0]) else { return false }; for m in &parts[1..parts.len() - 1] { match rest.find(m) { Some(i) => rest = &rest[i + m.len()..], None => return false } } rest.ends_with(parts[parts.len() - 1])
}
/// A range of IPv4 addresses.
#[derive(Debug, Clone, Copy, PartialEq)] pub struct Block { pub from: u32, pub to: u32 }
impl Block {
    pub fn read(s: &str) -> Option<Self> { let (a, n) = s.trim().split_once('/').unwrap_or((s.trim(), "32")); let a = u32::from(a.parse::<std::net::Ipv4Addr>().ok()?); let n: u32 = n.parse().ok().filter(|n| *n <= 32)?; let m = if n == 0 { 0 } else { u32::MAX << (32 - n) }; Some(Self { from: a & m, to: a & m | !m }) }
    pub fn within(self, o: Self) -> bool { self.from >= o.from && self.to <= o.to } pub fn meets(self, o: Self) -> bool { self.from <= o.to && o.from <= self.to }
}
/// Whether every port in "443", "80-90" or "*" is one of these.
pub fn ports_ok(s: &str, ok: &[u16]) -> Option<bool> { let s = s.trim(); if s == "*" || s.is_empty() { return Some(false); } let (a, b) = s.split_once('-').unwrap_or((s, s)); let (a, b): (u32, u32) = (a.trim().parse().ok()?, b.trim().parse().ok()?); Some(b >= a && b - a < 4096 && (a..=b).all(|p| ok.iter().any(|o| u32::from(*o) == p))) }

#[cfg(test)] mod tests { use super::*;
    #[test] fn the_example_in_the_readme_is_right() { let t = include_str!("../README.md"); let t = t.split("```json").nth(1).unwrap().split("```").next().unwrap(); let r: Rules = serde_json::from_str(t).unwrap(); assert!(crate::scheme::faults(&r.address_plan).is_empty() && r.address_plan.len() == 3); if let Ok(p) = std::env::var("RULES_IN") { let r = Rules::read(std::path::Path::new(&p)).unwrap(); println!("{:#?}", r.address_plan); } }
    #[test] fn small() {
        assert!(fits("rg-*-canadacentral", "rg-app-dev-canadacentral")); assert!(!fits("rg-*-*-x", "rg-x")); assert!(fits("sa*", "SAdata")); assert!(fits("*", "")); assert!(!fits("rg-a", "rg-ab")); assert!(!fits("a*a", "a"));
        let b = |s| Block::read(s).unwrap(); assert!(b("10.20.4.0/24").within(b("10.20.0.0/16"))); assert!(!b("10.20.0.0/15").within(b("10.20.0.0/16"))); assert!(b("10.0.0.0/8").meets(b("10.20.1.0/24"))); assert!(!b("10.20.0.0/24").meets(b("10.20.1.0/24"))); assert_eq!(Block::read("10.0.0.0/33"), None); assert_eq!(Block::read("fd00::/8"), None); assert_eq!(b("0.0.0.0/0").to, u32::MAX);
        assert_eq!(ports_ok("443", &[443]), Some(true)); assert_eq!(ports_ok("440-443", &[443]), Some(false)); assert_eq!(ports_ok("*", &[443]), Some(false)); assert_eq!(ports_ok("https", &[443]), None); assert_eq!(ports_ok("0-65535", &[443]), Some(false));
    }
} 
