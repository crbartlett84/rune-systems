//! The engine's memory. Windows only says what is open right now; this turns a
//! series of those snapshots into flows with an owner, a direction and a history.
//! No Windows calls here, so all of it is tested on any machine.
use std::collections::{HashMap, HashSet, VecDeque};
use std::net::{IpAddr, SocketAddr};
use std::sync::Arc;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum Proto { Tcp, Udp }

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub enum State { Listening, Open, SynSent, SynReceived, FinWait1, FinWait2, CloseWait, Closing, LastAck, TimeWait, Closed, Bound }

impl State {
    pub fn from_mib(n: u32) -> State {
        match n { 2 => State::Listening, 3 => State::SynSent, 4 => State::SynReceived, 5 => State::Open, 6 => State::FinWait1, 7 => State::FinWait2, 8 => State::CloseWait, 9 => State::Closing, 10 => State::LastAck, 11 => State::TimeWait, _ => State::Closed }
    }
    /// What a person reads.
    pub fn label(self) -> &'static str {
        match self { State::Listening => "Listening", State::Open => "Connected", State::SynSent => "Connecting", State::SynReceived => "Answering", State::FinWait1 | State::FinWait2 | State::Closing | State::LastAck => "Closing", State::CloseWait => "Other end closed", State::TimeWait => "Winding down", State::Closed => "Closed", State::Bound => "Open" }
    }
    /// What netstat and tcpvcon call it.
    pub fn code(self) -> &'static str {
        match self { State::Listening => "LISTENING", State::Open => "ESTABLISHED", State::SynSent => "SYN_SENT", State::SynReceived => "SYN_RECEIVED", State::FinWait1 => "FIN_WAIT_1", State::FinWait2 => "FIN_WAIT_2", State::CloseWait => "CLOSE_WAIT", State::Closing => "CLOSING", State::LastAck => "LAST_ACK", State::TimeWait => "TIME_WAIT", State::Closed => "CLOSED", State::Bound => "" }
    }
}

/// `owner` is only set for listeners and UDP, where two programs can share a port.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct Key { pub proto: Proto, pub local: SocketAddr, pub remote: Option<SocketAddr>, pub owner: u32 }

/// One line of a Windows table.
#[derive(Clone, Debug)]
pub struct Raw { pub proto: Proto, pub local: SocketAddr, pub remote: Option<SocketAddr>, pub pid: u32, pub state: State, pub created: Option<u64>, pub service: Option<Arc<str>>, pub traffic: Option<(u64, u64)> }

impl Raw {
    pub fn key(&self) -> Key { Key { proto: self.proto, local: self.local, remote: self.remote, owner: if self.remote.is_none() { self.pid } else { 0 } } }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Proc {
    pub pid: u32,
    pub name: String,
    pub started: Option<u64>,
    pub path: Option<String>,
    pub description: Option<String>,
    pub company: Option<String>,
    pub user: Option<String>,
    pub command: Option<String>,
    /// Nearest first: what launched it, what launched that, and so on.
    pub launched_by: Vec<(u32, String)>,
    pub services: Vec<String>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Direction { In, Out, None }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Change { None, New, Changed, Gone }

#[derive(Clone, Debug)]
pub struct Endpoint {
    pub id: u64,
    pub key: Key,
    pub proc: Arc<Proc>,
    pub state: State,
    pub service: Option<Arc<str>>,
    pub direction: Direction,
    /// Set when the other end is a program on this same PC.
    pub peer: Option<Arc<Proc>>,
    pub created: Option<u64>,
    pub first_seen: u64,
    pub closed: Option<u64>,
    /// Bytes sent and received since RuneFlow began counting. None when Windows won't say.
    pub traffic: Option<(u64, u64)>,
    pub rate: (u64, u64),
    pub change: Change,
    pub changed_at: u64,
}

impl Endpoint {
    pub fn is_port(&self) -> bool { self.key.remote.is_none() }
    pub fn since(&self) -> u64 { self.created.unwrap_or(self.first_seen) }
    /// Reachable from other machines, as far as the address it is bound to goes.
    pub fn beyond_this_pc(&self) -> bool { self.is_port() && !self.key.local.ip().is_loopback() }
    pub fn highlight(&self, now: u64) -> Change { if self.change != Change::None && now.saturating_sub(self.changed_at) < HIGHLIGHT_MS { self.change } else { Change::None } }
}

pub const HIGHLIGHT_MS: u64 = 2_000;
pub const HISTORY_MAX: usize = 5_000;

#[derive(Default)]
pub struct Tracker { live: HashMap<Key, Endpoint>, history: VecDeque<Endpoint>, next_id: u64, primed: bool }

impl Tracker {
    /// `lookup` gives the full process behind a PID.
    pub fn update(&mut self, rows: Vec<Raw>, now: u64, mut lookup: impl FnMut(u32) -> Arc<Proc>) {
        let mut seen: HashSet<Key> = HashSet::with_capacity(rows.len());
        // Direction needs the listeners first.
        let listening: Vec<(SocketAddr, u32)> = rows.iter().filter(|r| r.state == State::Listening).map(|r| (r.local, r.pid)).collect();
        for r in rows {
            let key = r.key();
            if !seen.insert(key) { continue; }
            // The same addresses and ports with a new start time or a new owner is a new flow.
            let replaced = self.live.get(&key).is_some_and(|e| {
                // Several sockets can hold one UDP port or listener, in any order, so only a flow's start time counts.
                let recreated = key.remote.is_some() && matches!((e.created, r.created), (Some(a), Some(b)) if a != b);
                let handed_over = r.pid != 0 && e.proc.pid != 0 && r.pid != e.proc.pid;
                recreated || (handed_over && r.created.is_none())
            });
            if replaced && let Some(old) = self.live.remove(&key) { self.retire(old, now); }
            if let Some(e) = self.live.get_mut(&key) {
                if e.state != r.state { e.state = r.state; e.change = Change::Changed; e.changed_at = now; }
                // Windows drops the owner while a closed flow winds down. Keep the one we knew.
                if r.pid != 0 && r.pid != e.proc.pid { e.proc = lookup(r.pid); }
                if e.service.is_none() { e.service = r.service; }
                if r.traffic.is_some() { e.traffic = r.traffic; }
                continue;
            }
            let direction = match r.remote {
                None => Direction::None,
                Some(_) if listening.iter().any(|(l, _)| l.port() == r.local.port() && (l.ip() == r.local.ip() || l.ip().is_unspecified())) => Direction::In,
                Some(_) => Direction::Out,
            };
            self.next_id += 1;
            self.live.insert(key, Endpoint {
                id: self.next_id, key, proc: lookup(r.pid), state: r.state, service: r.service, direction, peer: None,
                created: r.created, first_seen: now, closed: None, traffic: r.traffic, rate: (0, 0),
                change: if self.primed { Change::New } else { Change::None }, changed_at: now,
            });
        }
        let gone: Vec<Key> = self.live.keys().filter(|k| !seen.contains(k)).copied().collect();
        for k in gone { if let Some(e) = self.live.remove(&k) { self.retire(e, now); } }
        // Both ends on this PC: each side names the other.
        let ends: HashMap<(SocketAddr, SocketAddr), Arc<Proc>> = self.live.values().filter_map(|e| Some(((e.key.local, e.key.remote?), e.proc.clone()))).collect();
        for e in self.live.values_mut() {
            if e.key.proto == Proto::Tcp && let Some(remote) = e.key.remote && let Some(p) = ends.get(&(remote, e.key.local)) && p.pid != 0 { e.peer = Some(p.clone()); }
        }
        self.primed = true;
    }

    fn retire(&mut self, mut e: Endpoint, now: u64) {
        e.closed = Some(now); e.change = Change::Gone; e.changed_at = now; e.rate = (0, 0);
        self.history.push_front(e);
        self.history.truncate(HISTORY_MAX);
    }

    /// Fresh byte counts for flows we already track. `ms` is the time since the last count.
    pub fn count(&mut self, counts: &HashMap<Key, (u64, u64)>, ms: u64) {
        for e in self.live.values_mut() {
            let Some(&(tx, rx)) = counts.get(&e.key) else { e.rate = (0, 0); continue };
            if let Some((a, b)) = e.traffic && ms > 0 { e.rate = (tx.saturating_sub(a) * 1000 / ms, rx.saturating_sub(b) * 1000 / ms); }
            e.traffic = Some((tx, rx));
        }
    }

    pub fn live(&self) -> impl Iterator<Item = &Endpoint> { self.live.values() }
    pub fn history(&self) -> impl Iterator<Item = &Endpoint> { self.history.iter() }
    pub fn clear_history(&mut self) { self.history.clear(); }

    /// Every flow and port a process owns. Per-process capture will filter on these.
    pub fn owned_by(&self, pid: u32) -> Vec<Key> { self.live.values().filter(|e| e.proc.pid == pid).map(|e| e.key).collect() }

    /// Open now, plus what closed a moment ago so it can be shown leaving.
    pub fn current(&self, now: u64) -> Vec<Endpoint> {
        self.live.values().chain(self.history.iter().take_while(|e| now.saturating_sub(e.changed_at) < HIGHLIGHT_MS)).cloned().collect()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trust {
    /// Still being checked.
    Checking,
    Signed(String),
    /// A Store app: Windows checks the whole package rather than each file.
    StorePackage,
    Unsigned,
    /// Signed, but the check failed. Says why.
    Bad(String),
    /// Windows won't let us read the file.
    Unreadable,
    /// The kernel itself.
    Windows,
}
impl Trust { pub fn flagged(&self) -> bool { matches!(self, Trust::Unsigned | Trust::Bad(_)) } }

/// Search: every word must match something. `pid:`, `port:` and `ip:` narrow it.
pub fn matches(query: &str, e: &Endpoint, host: Option<&str>, publisher: &str) -> bool {
    query.split_whitespace().all(|word| {
        let w = word.to_lowercase();
        if let Some(v) = w.strip_prefix("pid:") { return e.proc.pid.to_string() == v; }
        if let Some(v) = w.strip_prefix("port:") { return e.key.local.port().to_string() == v || e.key.remote.is_some_and(|r| r.port().to_string() == v); }
        if let Some(v) = w.strip_prefix("ip:") { return e.key.local.ip().to_string().starts_with(v) || e.key.remote.is_some_and(|r| r.ip().to_string().starts_with(v)); }
        let has = |s: &str| s.to_lowercase().contains(&w);
        has(&e.proc.name) || e.proc.pid.to_string() == w || has(publisher) || e.proc.description.as_deref().is_some_and(has)
            || e.proc.services.iter().any(|s| has(s)) || e.service.as_deref().is_some_and(has) || host.is_some_and(has)
            || has(e.state.label()) || has(e.state.code()) || has(match e.key.proto { Proto::Tcp => "tcp", Proto::Udp => "udp" })
            || has(&e.key.local.to_string()) || e.key.remote.is_some_and(|r| has(&r.to_string()) || port_name(r.port()).is_some_and(has))
            || port_name(e.key.local.port()).is_some_and(|n| e.is_port() && has(n))
    })
}

pub fn port_name(port: u16) -> Option<&'static str> {
    Some(match port { 20 | 21 => "FTP", 22 => "SSH", 23 => "Telnet", 25 => "Mail (SMTP)", 53 => "DNS", 67 | 68 => "DHCP", 80 => "HTTP", 88 => "Kerberos", 110 => "Mail (POP3)", 123 => "Time (NTP)", 135 => "Windows RPC", 137..=139 => "NetBIOS", 143 => "Mail (IMAP)", 161 => "SNMP", 389 => "LDAP", 443 => "HTTPS", 445 => "File sharing (SMB)", 465 | 587 => "Mail (SMTP)", 500 | 4500 => "IPsec VPN", 546 | 547 => "DHCPv6", 636 => "LDAPS", 853 => "DNS over TLS", 993 => "Mail (IMAP)", 995 => "Mail (POP3)", 1433 => "SQL Server", 1883 => "MQTT", 1900 => "Device discovery (SSDP)", 2049 => "NFS", 3306 => "MySQL", 3389 => "Remote Desktop", 3702 => "Device discovery (WSD)", 5040 => "Windows device platform", 5222 | 5223 | 5228 => "Push messages", 5353 => "Local names (mDNS)", 5355 => "Local names (LLMNR)", 5357 => "Device discovery (WSD)", 5432 => "PostgreSQL", 5985 | 5986 => "Remote management (WinRM)", 6379 => "Redis", 8080 => "HTTP (alternate)", 8443 => "HTTPS (alternate)", 8883 => "MQTT over TLS", 32400 => "Plex", 51820 => "WireGuard", _ => return None })
}

pub fn bytes(n: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let (mut v, mut i) = (n as f64, 0);
    while v >= 999.5 && i < 4 { v /= 1024.0; i += 1; }
    if i == 0 { format!("{n} B") } else if v < 9.95 { format!("{v:.1} {}", U[i]) } else { format!("{v:.0} {}", U[i]) }
}
pub fn lasted(ms: u64) -> String {
    let s = ms / 1000;
    match s { 0 => "under 1 s".into(), 1..60 => format!("{s} s"), 60..3600 => format!("{} min", s / 60), 3600..86400 => format!("{} h {} min", s / 3600, s % 3600 / 60), _ => format!("{} d {} h", s / 86400, s % 86400 / 3600) }
}

/// One CSV cell. Host names come from other people's DNS, so a cell that a
/// spreadsheet would run as a formula is made plain text.
pub fn csv(cell: &str) -> String {
    let safe = if cell.starts_with(['=', '+', '-', '@', '\t', '\r']) { format!("'{cell}") } else { cell.to_string() };
    if safe.contains([',', '"', '\n', '\r']) { format!("\"{}\"", safe.replace('"', "\"\"")) } else { safe }
}

/// The useful lines of a registry record: (owner, country, range).
pub fn registrant(record: &str) -> (Option<String>, Option<String>, Option<String>) {
    let get = |keys: &[&str]| keys.iter().find_map(|k| record.lines().find_map(|l| { let (a, b) = l.split_once(':')?; (a.trim().eq_ignore_ascii_case(k) && !b.trim().is_empty()).then(|| b.trim().to_string()) }));
    (get(&["OrgName", "org-name", "owner", "descr", "CustName", "netname", "NetName"]), get(&["Country"]), get(&["NetRange", "inetnum", "inet6num", "CIDR"]))
}

pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => !(a.is_private() || a.is_loopback() || a.is_link_local() || a.is_unspecified() || a.is_multicast() || a.is_broadcast() || (a.octets()[0] == 100 && (64..128).contains(&a.octets()[1]))),
        IpAddr::V6(a) => match a.to_ipv4_mapped() { Some(v4) => is_public(IpAddr::V4(v4)), None => !(a.is_loopback() || a.is_unspecified() || a.is_multicast() || (a.segments()[0] & 0xfe00) == 0xfc00 || (a.segments()[0] & 0xffc0) == 0xfe80) },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn p(pid: u32) -> Arc<Proc> { Arc::new(Proc { pid, name: format!("p{pid}.exe"), ..Default::default() }) }
    fn tcp(l: &str, r: &str, pid: u32, state: State) -> Raw { Raw { proto: Proto::Tcp, local: l.parse().unwrap(), remote: (!r.is_empty()).then(|| r.parse().unwrap()), pid, state, created: None, service: None, traffic: None } }
    fn only(t: &Tracker) -> &Endpoint { assert_eq!(t.live().count(), 1); t.live().next().unwrap() }

    #[test] fn first_look_is_not_news() {
        let mut t = Tracker::default();
        t.update(vec![tcp("10.0.0.2:5000", "1.1.1.1:443", 7, State::Open)], 1000, p);
        assert_eq!(only(&t).highlight(1000), Change::None);
        t.update(vec![tcp("10.0.0.2:5000", "1.1.1.1:443", 7, State::Open), tcp("10.0.0.2:5001", "1.1.1.1:443", 7, State::Open)], 2000, p);
        assert_eq!(t.live().filter(|e| e.highlight(2000) == Change::New).count(), 1);
        assert!(t.live().all(|e| e.highlight(2000 + HIGHLIGHT_MS) == Change::None));
    }
    #[test] fn owner_survives_the_wind_down() {
        let mut t = Tracker::default();
        t.update(vec![tcp("10.0.0.2:5000", "1.1.1.1:443", 7, State::Open)], 0, p);
        t.update(vec![tcp("10.0.0.2:5000", "1.1.1.1:443", 0, State::TimeWait)], 1, p);
        assert_eq!((only(&t).proc.pid, only(&t).state, only(&t).change), (7, State::TimeWait, Change::Changed));
        t.update(vec![], 2, p);
        assert_eq!(t.history().next().unwrap().proc.pid, 7);
        assert_eq!(t.current(2).len(), 1);
        assert_eq!(t.current(2 + HIGHLIGHT_MS).len(), 0);
        assert_eq!(t.history().count(), 1);
    }
    #[test] fn reused_ports_are_a_new_flow() {
        let mut t = Tracker::default();
        let mut a = tcp("10.0.0.2:5000", "1.1.1.1:443", 7, State::Open); a.created = Some(1);
        let mut b = a.clone(); b.created = Some(9); b.pid = 8;
        t.update(vec![a], 0, p); t.update(vec![b], 1, p);
        assert_eq!((only(&t).proc.pid, t.history().count(), t.history().next().unwrap().proc.pid), (8, 1, 7));
        t.update(vec![tcp("10.0.0.2:5000", "1.1.1.1:443", 9, State::Open)], 2, p);
        assert_eq!((only(&t).proc.pid, t.history().count()), (9, 2));
    }
    #[test] fn direction_and_both_ends() {
        let mut t = Tracker::default();
        t.update(vec![tcp("0.0.0.0:80", "", 1, State::Listening), tcp("127.0.0.1:80", "127.0.0.1:5000", 1, State::Open), tcp("127.0.0.1:5000", "127.0.0.1:80", 2, State::Open), tcp("10.0.0.2:6000", "9.9.9.9:443", 2, State::Open)], 0, p);
        let by = |port: u16, rem: bool| t.live().find(|e| e.key.local.port() == port && e.key.remote.is_some() == rem).unwrap();
        assert_eq!(by(80, true).direction, Direction::In);
        assert_eq!(by(80, true).peer.as_ref().unwrap().pid, 2);
        assert_eq!(by(5000, true).direction, Direction::Out);
        assert_eq!(by(5000, true).peer.as_ref().unwrap().pid, 1);
        assert!(by(6000, true).peer.is_none());
        assert!(by(80, false).beyond_this_pc() && !by(80, true).beyond_this_pc());
        assert_eq!(t.owned_by(1).len(), 2);
    }
    #[test] fn a_listener_that_stops_does_not_flip_direction() {
        let mut t = Tracker::default();
        t.update(vec![tcp("0.0.0.0:80", "", 1, State::Listening), tcp("10.0.0.2:80", "9.9.9.9:5000", 1, State::Open)], 0, p);
        t.update(vec![tcp("10.0.0.2:80", "9.9.9.9:5000", 1, State::Open)], 1, p);
        assert_eq!(only(&t).direction, Direction::In);
    }
    #[test] fn shared_udp_ports_stay_apart() {
        let mut t = Tracker::default();
        let u = |pid| Raw { proto: Proto::Udp, state: State::Bound, ..tcp("0.0.0.0:5353", "", pid, State::Bound) };
        t.update(vec![u(1), u(2), u(3)], 0, p);
        assert_eq!(t.live().count(), 3);
    }
    #[test] fn a_port_held_by_several_sockets_does_not_flicker() {
        let mut t = Tracker::default();
        let u = |c| Raw { proto: Proto::Udp, created: Some(c), ..tcp("0.0.0.0:53", "", 1, State::Bound) };
        t.update(vec![u(1), u(2)], 0, p);
        t.update(vec![u(2), u(1)], 1, p);
        assert_eq!((t.live().count(), t.history().count(), t.current(1).len()), (1, 0, 1));
    }
    #[test] fn rates() {
        let mut t = Tracker::default();
        let r = tcp("10.0.0.2:5000", "1.1.1.1:443", 7, State::Open);
        t.update(vec![r.clone()], 0, p);
        t.count(&HashMap::from([(r.key(), (100, 1000))]), 1000);
        assert_eq!(only(&t).rate, (0, 0));
        t.count(&HashMap::from([(r.key(), (300, 5000))]), 2000);
        assert_eq!((only(&t).rate, only(&t).traffic), ((100, 2000), Some((300, 5000))));
    }
    #[test] fn history_is_capped() {
        let mut t = Tracker::default();
        for i in 0..(HISTORY_MAX as u64 + 50) { t.update(vec![tcp(&format!("10.0.0.2:{}", 1 + i % 60000), "1.1.1.1:443", 7, State::Open)], i, p); }
        assert_eq!(t.history().count(), HISTORY_MAX);
    }
    #[test] fn search() {
        let mut t = Tracker::default();
        t.update(vec![tcp("10.0.0.2:5000", "1.1.1.1:443", 7, State::Open)], 0, p);
        let e = only(&t);
        for q in ["", "p7", "P7.EXE https", "port:443", "pid:7", "ip:1.1.", "one.one established", "cloudflare"] { assert!(matches(q, e, Some("one.one.one.one"), "Cloudflare, Inc."), "{q}"); }
        for q in ["port:44", "pid:70", "p7 udp", "ip:1.1.1.2"] { assert!(!matches(q, e, None, ""), "{q}"); }
    }
    #[test] fn registry_records() {
        assert_eq!(registrant("NetRange:       1.0.0.0 - 1.0.0.255\nOrgName:        Example Org\nCountry:        CA\n"), (Some("Example Org".into()), Some("CA".into()), Some("1.0.0.0 - 1.0.0.255".into())));
        assert_eq!(registrant("inetnum: 9.9.9.0/24\nnetname: NINE\ncountry: DE"), (Some("NINE".into()), Some("DE".into()), Some("9.9.9.0/24".into())));
        assert_eq!(registrant("nothing useful"), (None, None, None));
    }
    #[test] fn words_and_numbers() {
        assert_eq!([bytes(0), bytes(999), bytes(1023), bytes(1536), bytes(52_428_800)], ["0 B", "999 B", "1.0 KB", "1.5 KB", "50 MB"]);
        assert_eq!([lasted(400), lasted(59_999), lasted(3_660_000), lasted(90_000_000)], ["under 1 s", "59 s", "1 h 1 min", "1 d 1 h"]);
        assert_eq!([csv("a,b"), csv("=cmd()"), csv("say \"hi\"")], ["\"a,b\"", "'=cmd()", "\"say \"\"hi\"\"\""]);
        assert!(is_public("8.8.8.8".parse().unwrap()) && !is_public("192.168.1.1".parse().unwrap()) && !is_public("fe80::1".parse().unwrap()) && !is_public("::ffff:10.0.0.1".parse().unwrap()) && !is_public("100.100.1.1".parse().unwrap()));
    }
}
