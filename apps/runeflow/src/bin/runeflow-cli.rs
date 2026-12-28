//! The same facts for scripts. Takes the switches tcpvcon does:
//!   runeflow-cli [-a] [-c] [-n] [process name or PID]
#[cfg(not(windows))] fn main() { eprintln!("RuneFlow runs on Windows."); }
#[cfg(windows)]
fn main() {
    use runeflow::{engine, model::*, net};
    use std::{collections::HashMap, io::Write, net::IpAddr};
    let (mut all, mut csv_out, mut numeric, mut only) = (false, false, false, None);
    for a in std::env::args().skip(1) {
        match a.to_lowercase().trim_start_matches('/') {
            "-a" => all = true, "-c" => csv_out = true, "-n" => numeric = true,
            "-?" | "-h" | "--help" | "?" => { println!("runeflow-cli [-a] [-c] [-n] [process name or PID]\n\n  -a  Show everything, not only connected TCP\n  -c  Print as CSV\n  -n  Don't look up names for addresses"); return; }
            s if s.starts_with('-') => { eprintln!("Unknown switch {a}. Try --help."); std::process::exit(2); }
            s => only = Some(s.trim_end_matches(".exe").to_string()),
        }
    }
    net::start_winsock();
    let Some(rows) = net::scan(|_| false) else { eprintln!("Windows didn't return its connection tables."); std::process::exit(1) };
    let (list, services) = (rune_win::process::list(), rune_win::service::by_pid());
    let mut t = Tracker::default();
    let mut seen: HashMap<u32, std::sync::Arc<Proc>> = HashMap::new();
    let now = engine::now_ms();
    t.update(rows, now, |pid| seen.entry(pid).or_insert_with(|| std::sync::Arc::new(engine::describe(pid, &list, &services))).clone());
    let mut flows: Vec<&Endpoint> = t.live().filter(|e| all || e.state == State::Open)
        .filter(|e| only.as_ref().is_none_or(|o| e.proc.pid.to_string() == *o || e.proc.name.to_lowercase().trim_end_matches(".exe") == o)).collect();
    flows.sort_by_key(|e| (e.proc.name.to_lowercase(), e.proc.pid, e.key.proto, e.key.local, e.key.remote));
    let mut names: HashMap<IpAddr, String> = HashMap::new();
    if !numeric {
        names = net::cached_names();
        let ask: std::collections::HashSet<IpAddr> = flows.iter().filter_map(|e| Some(e.key.remote?.ip())).filter(|ip| !names.contains_key(ip) && !ip.is_loopback() && !ip.is_unspecified()).collect();
        let found: Vec<_> = std::thread::scope(|s| { let h: Vec<_> = ask.into_iter().map(|ip| s.spawn(move || (ip, net::reverse(ip)))).collect(); h.into_iter().filter_map(|h| h.join().ok()).collect() });
        names.extend(found.into_iter().filter_map(|(ip, n)| Some((ip, n?))));
    }
    let mut trust: HashMap<String, Trust> = HashMap::new();
    let out = std::io::stdout(); let mut out = out.lock();
    if csv_out { let _ = writeln!(out, "Protocol,Process,PID,State,Local,Remote,Name,Direction,Service,Publisher,Launched by,Path"); }
    for e in flows {
        let host = e.key.remote.and_then(|r| names.get(&r.ip()).cloned()).unwrap_or_default();
        let remote = e.key.remote.map(|r| r.to_string()).unwrap_or_default();
        let proto = if e.key.proto == Proto::Tcp { "TCP" } else { "UDP" };
        let line = if csv_out {
            let publisher = match e.proc.path.as_ref().map(|p| trust.entry(p.clone()).or_insert_with(|| engine::trust_of_file(p)).clone()) { Some(Trust::Signed(s)) => s, Some(Trust::StorePackage) => "Store app".into(), Some(Trust::Unsigned) => "UNSIGNED".into(), Some(Trust::Bad(s)) => format!("BAD SIGNATURE: {s}"), _ => String::new() };
            let dir = match e.direction { Direction::In => "In", Direction::Out => "Out", Direction::None => "" };
            [proto, &e.proc.name, &e.proc.pid.to_string(), e.state.code(), &e.key.local.to_string(), &remote, &host, dir, e.service.as_deref().unwrap_or(""), &publisher, e.proc.launched_by.first().map_or("", |p| &p.1), e.proc.path.as_deref().unwrap_or("")].map(csv).join(",")
        } else {
            let shown = if host.is_empty() { remote } else { format!("{host}:{}", e.key.remote.unwrap().port()) };
            format!("{proto}  {:<28} {:>6}  {:<12} {:<44} {shown}", e.proc.name, e.proc.pid, e.state.code(), e.key.local.to_string())
        };
        // A closed pipe (such as `| more`, then Q) is a normal way to stop.
        if writeln!(out, "{line}").is_err() { return; }
    }
}
