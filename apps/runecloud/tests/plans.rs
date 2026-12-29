use cloud::{plan::{self, Act, Level, Plan}, rules::Rules};
use std::path::{Path, PathBuf};
fn at(f: &str) -> PathBuf { Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/plans").join(f) }
fn acts(p: &Plan) -> Vec<(&str, Act)> { p.items.iter().map(|i| (i.address.as_str(), i.act)).collect() }
fn said(p: &Plan, l: Level, a: &str, part: &str) { assert!(p.flags.iter().any(|f| f.level == l && f.address.contains(a) && f.text.contains(part)), "no {l:?} about {a} saying {part}:\n{:#?}", p.flags); }

/// Made by Terraform 1.17.3 itself, with one of every kind of change.
#[test] fn a_real_one() {
    let p = plan::open(&at("real.json"), &Rules::default(), &[]).unwrap();
    assert_eq!(acts(&p), [("terraform_data.old", Act::Destroy), ("random_password.p", Act::Replace), ("terraform_data.swap", Act::Replace), ("terraform_data.forget", Act::Forget), ("terraform_data.change", Act::Change), ("local_file.f", Act::Create), ("terraform_data.new", Act::Create), ("random_password.imported", Act::Import), ("terraform_data.after", Act::Move)]); assert_eq!(p.same, 1);
    let swap = p.items.iter().find(|i| i.address == "random_password.p").unwrap(); assert_eq!(swap.lines[0].path, "length"); assert!(swap.lines[0].forces); assert_eq!((swap.lines[0].was.as_deref(), swap.lines[0].now.as_deref()), (Some("13"), Some("14")));
    assert_eq!(p.items.iter().find(|i| i.act == Act::Move).unwrap().from.as_deref(), Some("terraform_data.before")); assert_eq!(p.drift[0].address, "local_file.f"); said(&p, Level::Look, "local_file.f", "deleted outside"); said(&p, Level::Stop, "check.size", "Size must stay 1."); assert_eq!(p.outputs, [("size".to_string(), "Changed".to_string())]);
    let all = format!("{p:?}{}", p.record()); for s in ["hunter2", "imported-secret"] { assert!(!all.contains(s), "{s} got out"); }
    let raw = std::fs::read_to_string(at("real.json")).unwrap(); assert!(raw.contains("hunter2"), "the plan should have a secret in it for this to mean anything");
}
#[test] fn an_azure_one() {
    let r = Rules::read(&at("rules.json")).unwrap(); let used = [("/subscriptions/x/resourcegroups/y/providers/microsoft.network/virtualnetworks/vnet-payroll-dev-001".to_string(), "10.21.4.0/24".to_string())]; let p = plan::open(&at("azure.json"), &r, &used).unwrap();
    said(&p, Level::Stop, "mssql_database.payroll", "collation"); said(&p, Level::Stop, "old_exports", "can't bring back"); said(&p, Level::Look, "interface.spare", "destroyed"); said(&p, Level::Stop, "security_group.payroll", "\"allow-rdp-temp\" lets anyone in on port 3389"); said(&p, Level::Look, "rule.sql", "10.20.0.0/22 in on port 1433. Only 443");
    said(&p, Level::Look, "group.reports", "\"reports-dev\" doesn't fit"); said(&p, Level::Look, "group.reports", "eastus"); said(&p, Level::Stop, "network.reports", "overlaps 10.21.4.0/24, which vnet-payroll-dev-001"); said(&p, Level::Stop, "network.lab", "outside your ranges"); said(&p, Level::Look, "account.reports", "public internet"); said(&p, Level::Unsure, "vault.reports", "public_network_access_enabled"); said(&p, Level::Look, "assignment.pipeline", "Contributor"); said(&p, Level::Unsure, "azapi_resource.hub_rule", "azapi"); said(&p, Level::Look, "reports_old", "min_tls_version");
    assert!(!p.flags.iter().any(|f| f.text.contains("allow-https"))); assert_eq!(p.items.iter().filter(|i| i.noise).count(), 7); assert!(p.items.iter().rev().take(7).all(|i| i.noise));
    let n = p.items.iter().find(|i| i.address.ends_with("group.payroll")).unwrap(); assert!(n.lines.iter().all(|l| l.path.contains("allow-rdp-temp")), "{:?}", n.lines);
    let t = p.record(); for s in ["open-sesame", "abracadabra"] { assert!(!t.contains(s) && !format!("{p:?}").contains(s)); } for s in ["What this change does", "2 destroyed, 1 replaced", "because of collation", "Tags only: 7", "Confirm a backup", "Stop: "] { assert!(t.contains(s), "{s}\n{t}"); }
    // With nothing to go on, the built-in rules still catch the worst of it.
    let p = plan::open(&at("azure.json"), &Rules::default(), &[]).unwrap(); said(&p, Level::Stop, "security_group.payroll", "3389"); assert!(!p.flags.iter().any(|f| f.text.contains("1433") || f.text.contains("is allowed")), "a private source is nobody else's business"); assert!(!p.flags.iter().any(|f| f.text.contains("naming") || f.text.contains("ranges")));
}
#[test] fn things_that_are_not_plans() {
    let d = std::env::temp_dir().join(format!("rc-{}", std::process::id())); std::fs::create_dir_all(&d).unwrap(); let t = |b: &[u8]| { let f = d.join("x"); std::fs::write(&f, b).unwrap(); plan::open(&f, &Rules::default(), &[]) };
    for b in [&b""[..], b"{}", b"[]", b"hello", b"null", br#"{"version":4,"serial":3}"#] { assert!(t(b).unwrap_err().contains("plan"), "{b:?}"); } assert!(t(br#"{"version":4,"serial":3}"#).unwrap_err().contains("state")); assert!(t(br#"{"format_version":"2.0","resource_changes":[]}"#).unwrap_err().contains("newer")); assert_eq!(t(br#"{"format_version":"1.2","resource_changes":[]}"#).unwrap().sum(), "This plan changes nothing.");
    let j = std::fs::read_to_string(at("azure.json")).unwrap(); let mut w = vec![0xff, 0xfe]; for u in j.encode_utf16() { w.extend(u.to_le_bytes()); } assert_eq!(t(&w).unwrap().items.len(), 21); let mut b = vec![0xef, 0xbb, 0xbf]; b.extend(j.bytes()); assert_eq!(t(&b).unwrap().items.len(), 21);
    // Named like a secret, but not marked as one.
    let p = t(br#"{"format_version":"1.2","resource_changes":[{"address":"a.b","mode":"managed","type":"a","name":"b","change":{"actions":["update"],"before":{"admin_password":"goldfish","list":[{"x":{"api-key":"goldfish"}}],"secret_name":"db"},"after":{"admin_password":"catfish","list":[{"x":{"api-key":"catfish"}}],"secret_name":"db2"},"after_unknown":{"list":true},"before_sensitive":{},"after_sensitive":{}}}]}"#).unwrap(); let d2 = format!("{p:?}"); assert!(!d2.contains("fish") && d2.contains("db2"), "{d2}");
    // An action it has never heard of is said out loud, not skipped.
    let p = t(br#"{"format_version":"1.9","resource_changes":[{"address":"a.b","mode":"managed","type":"a","name":"b","change":{"actions":["transmogrify"],"before":{},"after":{}}}]}"#).unwrap(); assert_eq!(p.items[0].act, Act::Unknown); said(&p, Level::Unsure, "a.b", "transmogrify");
    std::fs::write(d.join("r.json"), r#"{"regoins":["x"]}"#).unwrap(); assert!(Rules::read(&d.join("r.json")).unwrap_err().contains("regoins")); std::fs::remove_dir_all(&d).ok();
}
/// A saved plan file goes through Terraform. Set RUNECLOUD_TFPLAN to one, in its own folder, to run it.
#[test] fn a_saved_file() { let Some(f) = std::env::var_os("RUNECLOUD_TFPLAN") else { return eprintln!("RUNECLOUD_TFPLAN isn't set, so this wasn't checked.") }; let p = plan::open(Path::new(&f), &Rules::default(), &[]).unwrap(); assert_eq!(p.items.len(), 9); }
#[test] fn the_starter_rules_work() { let f = std::env::temp_dir().join(format!("rc-start-{}.json", std::process::id())); std::fs::write(&f, Rules::starter()).unwrap(); let r = Rules::read(&f).unwrap(); std::fs::remove_file(&f).ok(); assert_eq!(r.inbound_ports, Some(vec![443])); assert!(!r.precious.is_empty()); }
