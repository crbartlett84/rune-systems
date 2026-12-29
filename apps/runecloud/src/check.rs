//! The same checks, for a pipeline: runecloud-check plan.json [--rules rules.json] [--prices CAD] [--strict]
use cloud::{plan::{self, Level}, rules::Rules};
use std::{path::PathBuf, process::ExitCode};
fn main() -> ExitCode {
    let (mut file, mut rules, mut strict, mut cur) = (None, None, false, None); let mut a = std::env::args().skip(1);
    while let Some(x) = a.next() { match x.as_str() { "--rules" => rules = a.next().map(PathBuf::from).or(Some(PathBuf::new())), "--strict" => strict = true, "--prices" => match a.next().map(|c| c.to_uppercase()).filter(|c| c.len() == 3 && c.chars().all(|c| c.is_ascii_uppercase())) { Some(c) => cur = Some(c), None => { eprintln!("--prices needs a currency, like USD or CAD."); return ExitCode::from(2); } }, "-h" | "--help" => { println!("runecloud-check PLAN [--rules FILE] [--prices CURRENCY] [--strict]\n\nReads a Terraform plan and writes a change record.\nEnds with 1 if something breaks a rule, 2 if the plan couldn't be read.\n--strict also ends with 1 for anything that couldn't be checked.\n--prices looks up what it does to the bill in Azure's public price list. Only sizes and regions are sent."); return ExitCode::SUCCESS; } x if x.starts_with("--") => { eprintln!("There's no option {x}."); return ExitCode::from(2); } _ if file.is_none() => file = Some(PathBuf::from(x)), _ => { eprintln!("One plan at a time."); return ExitCode::from(2); } } }
    let Some(file) = file else { eprintln!("Which plan? Try: runecloud-check plan.json"); return ExitCode::from(2) };
    let r = match rules { Some(p) => Rules::read(&p), None => Ok(Rules::default()) }.and_then(|r| plan::open(&file, &r, &[]));
    match r { Ok(mut p) => { if let Some(c) = cur { p.bill = Some(cloud::price::Prices::default().bill(&p, &c)); } print!("{}", p.record()); if p.flagged(Level::Stop) > 0 || (strict && p.flagged(Level::Unsure) > 0) { ExitCode::FAILURE } else { ExitCode::SUCCESS } } Err(e) => { eprintln!("{e}"); ExitCode::from(2) } }
}
