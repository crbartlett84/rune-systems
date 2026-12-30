//! What Azure SQL costs: databases, elastic pools and managed instances, by what a plan says about them.
//! Computing is charged for each vCore, SQL Server's license comes on top unless you bring your own, and storage is charged
//! for as much as it may hold, plus 30% for its log. Hyperscale has no license, and only charges the storage it fills.
use super::*;

const DB: &str = "SQL Database"; const MI: &str = "SQL Managed Instance"; const POOL: &str = "SQL Database Single/Elastic Pool";
fn one(what: String, service: &'static str, product: String, sku: &str, meter: &str, region: Option<&str>, times: f64) -> Part { Part { region: region.map(String::from), skus: vec![sku.into()], meter: (!meter.is_empty()).then(|| meter.into()), product: Product::Is(product), times, ..part(&what, service) } }
fn yes(v: &Value) -> bool { *v == true }

pub(super) fn need(kind: &str, v: &Value, u: &Value) -> Option<Need> {
    let unsure = |ks: &[&str]| ks.iter().find(|k| u[**k] == true).map(|k| Need::Unknown(format!("Its {} isn't known until after the apply.", k.replace('_', " ")))); let near = |k: &str| s(v, k).to_lowercase().replace(' ', "");
    Some(match kind {
        "azurerm_mssql_database" => {
            if s(v, "elastic_pool_id") != "" || u["elastic_pool_id"] == true || s(v, "sku_name") == "ElasticPool" { return Some(Need::Free); } if let Some(n) = unsure(&["sku_name"]) { return Some(n); } let k = s(v, "sku_name"); let region = near(super::HOME); if k.is_empty() { return Some(Need::Unknown("The plan doesn't say its size.".into())); } if k.eq_ignore_ascii_case("free") { return Some(Need::Free); }
            if k.contains("_S_") { return Some(Need::Use); } if k.starts_with("DW") { return Some(Need::Unknown("RuneCloud can't price data warehouses.".into())); } if region.is_empty() { return Some(Need::Unknown("The plan doesn't say which region its server is in.".into())); } dtu(k, v["max_size_gb"].as_f64(), &region).unwrap_or_else(|| cores(k, None, v, &region, v["read_replica_count"].as_f64().unwrap_or(0.)))
        }
        "azurerm_mssql_elasticpool" => {
            if let Some(n) = unsure(&["sku", "location"]) { return Some(n); } let q = &v["sku"][0]; let (k, n) = (s(q, "name"), q["capacity"].as_f64().unwrap_or(0.)); let region = near("location");
            match k { "BasicPool" | "StandardPool" | "PremiumPool" => { let t = k.trim_end_matches("Pool"); Need::Parts(vec![one(format!("a {t} pool of {n:.0} eDTUs"), DB, format!("SQL Database Elastic Pool - {t}"), &format!("{n:.0} DTU Pack"), "", Some(&region), 1.)], "without storage beyond what comes with it") } _ => cores(k, Some(n), v, &region, v["high_availability_replica_count"].as_f64().unwrap_or(0.)) }
        }
        "azurerm_mssql_managed_instance" => {
            if let Some(n) = unsure(&["sku_name", "vcores", "location"]) { return Some(n); } if s(v, "instance_pool_id") != "" { return Some(Need::Unknown("It's in an instance pool, which RuneCloud can't price.".into())); } let k = s(v, "sku_name"); let n = v["vcores"].as_f64().unwrap_or(0.); let region = near("location"); let (t, hw) = k.split_once('_').unwrap_or((k, "")); let zr = yes(&v["zone_redundant_enabled"]);
            let (Some(tier), Some(hw)) = (match t { "GP" => Some("General Purpose"), "BC" => Some("Business Critical"), _ => None }, match hw { "Gen5" => Some("Compute Gen5"), "Gen8IM" => Some("Premium Series Compute"), "Gen8IH" => Some("Premium Series Memory Optimized Compute"), _ => None }) else { return Some(Need::Unknown(format!("RuneCloud can't price a {k} managed instance."))) }; if n < 1. { return Some(Need::Unknown("The plan doesn't say how many vCores it has.".into())); }
            let name = format!("{MI} {tier} - "); let mut p = vec![one(format!("{k} with {n:.0} vCores"), MI, format!("{name}{hw}"), "1 vCore", "vCore", Some(&region), n)]; if zr { p.push(one("zone redundancy".into(), MI, format!("{name}{hw}"), "1 vCore Zone Redundancy", "Zone Redundancy vCore", Some(&region), n)); } let own = s(v, "license_type") == "BasePrice"; if !own { p.push(one("its SQL license".into(), MI, format!("{name}SQL License"), "vCore", "vCore", None, n)); }
            // The first 32 GB come with it.
            let gb = v["storage_size_in_gb"].as_f64(); if let Some(g) = gb.filter(|g| *g > 32.) { let sku = format!("{tier}{}", if zr { " Zone Redundancy" } else { "" }); p.push(one(format!("{g:.0} GB"), MI, format!("{name}Storage"), &sku, &format!("{sku} Data Stored"), Some(&region), g - 32.)); }
            Need::Parts(p, note(gb.is_some(), own))
        }
        _ => return None,
    })
}
fn note(sized: bool, own: bool) -> &'static str { match (sized, own) { (true, true) => "with your own SQL license, without backups beyond what comes with it", (true, false) => "without backups beyond what comes with it", (false, true) => "with your own SQL license, without its storage, because the plan doesn't say how much", (false, false) => "without its storage, because the plan doesn't say how much" } }
/// The older sizes, charged by the day. Each has some storage in it.
fn dtu(k: &str, gb: Option<f64>, region: &str) -> Option<Need> {
    let up = k.to_uppercase(); let (t, sku, has) = match up.as_str() { "BASIC" => ("Basic", "B", 2.), x if ["S0", "S1", "S2", "S3", "S4", "S6", "S7", "S9", "S12"].contains(&x) => ("Standard", x, 250.), x if ["P1", "P2", "P4", "P6"].contains(&x) => ("Premium", x, 500.), x if ["P11", "P15"].contains(&x) => ("Premium", x, 4096.), _ => return None };
    let mut p = vec![one(k.into(), DB, format!("SQL Database Single {t}"), sku, "", Some(region), 1.)]; if let Some(g) = gb.filter(|g| *g > has) { p.push(one(format!("{:.0} GB more than comes with it", g - has), DB, format!("SQL Database {t} - Storage"), t, "Data Stored", Some(region), g - has)); } Some(Need::Parts(p, "without backups kept longer than usual"))
}
/// Sizes like GP_Gen5_4. A pool gives its vCores apart from its name.
fn cores(k: &str, pool: Option<f64>, v: &Value, region: &str, replicas: f64) -> Need {
    let no = || Need::Unknown(format!("RuneCloud can't price {}.", if k.is_empty() { "one without a size" } else { k })); let (body, n) = match pool { Some(n) => (k, n), None => match k.rsplit_once('_').and_then(|(b, n)| Some((b, n.parse::<f64>().ok()?))) { Some(x) => x, None => return no() } }; let Some((t, hw)) = body.split_once('_') else { return no() }; if n < 1. { return no(); } let label = if pool.is_some() { format!("a pool of {n:.0} vCores, {k}") } else { k.to_string() };
    if t == "HS" { let name = match hw { "Gen5" => "SQL Database SingleDB/Elastic Pool Hyperscale - Compute Gen5".to_string(), "PRMS" => format!("{POOL} Hyperscale - Premium Series Compute"), "MOPRMS" => format!("{POOL} Hyperscale - Premium Series Memory Optimized Compute"), "DC" => format!("{POOL} Hyperscale - Compute DC-Series"), _ => return no() }; return Need::Parts(vec![one(if replicas > 0. { format!("{label} and {replicas:.0} {} of it", if replicas > 1. { "copies" } else { "copy" }) } else { label }, DB, name, "1 vCore", "vCore", Some(region), n * (1. + replicas))], "without its storage, which grows with use"); }
    let (Some(tier), Some(hw)) = (match t { "GP" => Some("General Purpose"), "BC" => Some("Business Critical"), _ => None }, match hw { "Gen5" => Some("Gen5"), "Fsv2" => Some("FSv2 Series"), "DC" => Some("DC-Series"), "M" => Some("M Series"), _ => None }) else { return no() }; let zr = yes(&v["zone_redundant"]) && t == "GP"; let name = format!("{POOL} {tier} - ");
    let mut p = vec![one(label, DB, format!("{name}Compute {hw}"), "1 vCore", "vCore", Some(region), n)]; if zr { p.push(one("zone redundancy".into(), DB, format!("{name}Compute {hw}"), "1 vCore Zone Redundancy", "Zone Redundancy vCore", Some(region), n)); } let own = s(v, "license_type") == "BasePrice"; if !own { p.push(one("its SQL license".into(), DB, format!("{name}SQL License"), "vCore", "vCore", None, n)); }
    let gb = v["max_size_gb"].as_f64(); if let Some(g) = gb { let sku = format!("{tier}{}", if zr { " Zone Redundancy" } else { "" }); p.push(one(format!("up to {g:.0} GB"), DB, format!("{name}Storage"), &sku, &format!("{sku} Data Stored"), Some(region), g * 1.3)); } Need::Parts(p, note(gb.is_some(), own))
}
