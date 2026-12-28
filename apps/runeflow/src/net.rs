//! Windows' own tables of connections and ports, names for addresses, byte
//! counts, and the two things RuneFlow can change: closing a connection, and
//! asking a registry who owns an address.
use crate::model::*;
use rune_win::unix_ms;
use std::{collections::HashMap, ffi::c_void, mem::{size_of, zeroed}, net::*, ptr::null_mut, sync::Arc};
use windows_sys::Win32::{Foundation::*, NetworkManagement::{Dns::*, IpHelper::*}, Networking::WinSock::*};

fn v4(addr: u32, port: u32) -> SocketAddr { SocketAddr::new(IpAddr::V4(Ipv4Addr::from(addr.to_ne_bytes())), u16::from_be(port as u16)) }
fn v6(addr: [u8; 16], scope: u32, port: u32) -> SocketAddr { SocketAddr::V6(SocketAddrV6::new(Ipv6Addr::from(addr), u16::from_be(port as u16), 0, u32::from_be(scope))) }

/// Reads one table whole, growing the buffer until it fits.
fn table(mut ask: impl FnMut(*mut c_void, *mut u32) -> u32) -> Option<Vec<u64>> {
    let mut size = 64 * 1024u32;
    for _ in 0..8 {
        let mut buf = vec![0u64; size as usize / 8 + 1];
        size = (buf.len() * 8) as u32;
        match ask(buf.as_mut_ptr() as _, &mut size) {
            0 => return Some(buf),
            ERROR_INSUFFICIENT_BUFFER => size += 16 * 1024,
            _ => return None,
        }
    }
    None
}
unsafe fn rows<T>(buf: &[u64], first: usize) -> &[T] {
    unsafe {
        let n = *(buf.as_ptr() as *const u32) as usize;
        let max = (std::mem::size_of_val(buf) - first) / size_of::<T>();
        std::slice::from_raw_parts((buf.as_ptr() as *const u8).add(first) as *const T, n.min(max))
    }
}
fn created(t: i64) -> Option<u64> { unix_ms(t as u64) }

type Module = Option<Arc<str>>;
/// The service behind a socket. Several services can share one process, and only
/// the table row itself says which of them opened the port.
fn module(ask: impl Fn(*mut c_void, *mut u32) -> u32) -> Module {
    let mut size = 4096u32;
    let mut buf = vec![0u64; 512];
    if ask(buf.as_mut_ptr() as _, &mut size) != 0 { return None; }
    let info = unsafe { &*(buf.as_ptr() as *const TCPIP_OWNER_MODULE_BASIC_INFO) };
    let name = unsafe { read(info.pModuleName) };
    // For an ordinary program Windows just repeats the file name.
    (!name.is_empty() && !name.to_lowercase().ends_with(".exe")).then(|| name.into())
}
unsafe fn read(p: *const u16) -> String {
    if p.is_null() { return String::new(); }
    let mut n = 0;
    unsafe { while n < 1024 && *p.add(n) != 0 { n += 1; } String::from_utf16_lossy(std::slice::from_raw_parts(p, n)) }
}

/// Everything open right now. `known` skips the slow service question for rows
/// we have already asked about. None if Windows failed to answer, so a hiccup is
/// never mistaken for every connection closing at once.
pub fn scan(known: impl Fn(&Key) -> bool) -> Option<Vec<Raw>> {
    const V4: u32 = AF_INET as u32;
    const V6: u32 = AF_INET6 as u32;
    let mut out = Vec::with_capacity(512);
    let mut push = |mut r: Raw, ask: &dyn Fn() -> Module| { if r.pid != 0 && !known(&r.key()) { r.service = ask(); } out.push(r); };
    unsafe {
        let t = table(|p, n| GetExtendedTcpTable(p, n, 0, V4, TCP_TABLE_OWNER_MODULE_ALL, 0))?;
        for r in rows::<MIB_TCPROW_OWNER_MODULE>(&t, std::mem::offset_of!(MIB_TCPTABLE_OWNER_MODULE, table)) {
            let state = State::from_mib(r.dwState);
            let remote = (state != State::Listening).then(|| v4(r.dwRemoteAddr, r.dwRemotePort));
            push(Raw { proto: Proto::Tcp, local: v4(r.dwLocalAddr, r.dwLocalPort), remote, pid: r.dwOwningPid, state, created: created(r.liCreateTimestamp), service: None, traffic: None },
                &|| module(|p, n| GetOwnerModuleFromTcpEntry(r, TCPIP_OWNER_MODULE_INFO_BASIC, p, n)));
        }
        let t = table(|p, n| GetExtendedTcpTable(p, n, 0, V6, TCP_TABLE_OWNER_MODULE_ALL, 0))?;
        for r in rows::<MIB_TCP6ROW_OWNER_MODULE>(&t, std::mem::offset_of!(MIB_TCP6TABLE_OWNER_MODULE, table)) {
            let state = State::from_mib(r.dwState);
            let remote = (state != State::Listening).then(|| v6(r.ucRemoteAddr, r.dwRemoteScopeId, r.dwRemotePort));
            push(Raw { proto: Proto::Tcp, local: v6(r.ucLocalAddr, r.dwLocalScopeId, r.dwLocalPort), remote, pid: r.dwOwningPid, state, created: created(r.liCreateTimestamp), service: None, traffic: None },
                &|| module(|p, n| GetOwnerModuleFromTcp6Entry(r, TCPIP_OWNER_MODULE_INFO_BASIC, p, n)));
        }
        let t = table(|p, n| GetExtendedUdpTable(p, n, 0, V4, UDP_TABLE_OWNER_MODULE, 0))?;
        for r in rows::<MIB_UDPROW_OWNER_MODULE>(&t, std::mem::offset_of!(MIB_UDPTABLE_OWNER_MODULE, table)) {
            push(Raw { proto: Proto::Udp, local: v4(r.dwLocalAddr, r.dwLocalPort), remote: None, pid: r.dwOwningPid, state: State::Bound, created: created(r.liCreateTimestamp), service: None, traffic: None },
                &|| module(|p, n| GetOwnerModuleFromUdpEntry(r, TCPIP_OWNER_MODULE_INFO_BASIC, p, n)));
        }
        let t = table(|p, n| GetExtendedUdpTable(p, n, 0, V6, UDP_TABLE_OWNER_MODULE, 0))?;
        for r in rows::<MIB_UDP6ROW_OWNER_MODULE>(&t, std::mem::offset_of!(MIB_UDP6TABLE_OWNER_MODULE, table)) {
            push(Raw { proto: Proto::Udp, local: v6(r.ucLocalAddr, r.dwLocalScopeId, r.dwLocalPort), remote: None, pid: r.dwOwningPid, state: State::Bound, created: created(r.liCreateTimestamp), service: None, traffic: None },
                &|| module(|p, n| GetOwnerModuleFromUdp6Entry(r, TCPIP_OWNER_MODULE_INFO_BASIC, p, n)));
        }
    }
    Some(out)
}

fn row4(l: &SocketAddr, r: &SocketAddr) -> Option<MIB_TCPROW_LH> {
    let (IpAddr::V4(a), IpAddr::V4(b)) = (l.ip(), r.ip()) else { return None };
    unsafe {
        let mut m: MIB_TCPROW_LH = zeroed();
        m.dwLocalAddr = u32::from_ne_bytes(a.octets());
        m.dwLocalPort = l.port().to_be() as u32;
        m.dwRemoteAddr = u32::from_ne_bytes(b.octets());
        m.dwRemotePort = r.port().to_be() as u32;
        Some(m)
    }
}
fn row6(l: &SocketAddr, r: &SocketAddr) -> Option<MIB_TCP6ROW> {
    let (SocketAddr::V6(a), SocketAddr::V6(b)) = (l, r) else { return None };
    unsafe {
        let mut m: MIB_TCP6ROW = zeroed();
        m.State = MIB_TCP_STATE_ESTAB;
        m.LocalAddr.u.Byte = a.ip().octets();
        m.dwLocalScopeId = a.scope_id().to_be();
        m.dwLocalPort = a.port().to_be() as u32;
        m.RemoteAddr.u.Byte = b.ip().octets();
        m.dwRemoteScopeId = b.scope_id().to_be();
        m.dwRemotePort = b.port().to_be() as u32;
        Some(m)
    }
}

/// Bytes sent and received on one TCP connection. Windows only counts once asked,
/// and only for an administrator, so the first call starts the count.
pub fn traffic(k: &Key, start: bool) -> Option<(u64, u64)> {
    let remote = k.remote?;
    unsafe {
        let on = TCP_ESTATS_DATA_RW_v0 { EnableCollection: true };
        let mut set: TCP_ESTATS_DATA_RW_v0 = zeroed();
        let mut d: TCP_ESTATS_DATA_ROD_v0 = zeroed();
        let (rw, rws) = (&mut set as *mut _ as *mut u8, size_of::<TCP_ESTATS_DATA_RW_v0>() as u32);
        let (rod, rods) = (&mut d as *mut _ as *mut u8, size_of::<TCP_ESTATS_DATA_ROD_v0>() as u32);
        let r = if let Some(m) = row4(&k.local, &remote) {
            if start { SetPerTcpConnectionEStats(&m, TcpConnectionEstatsData, &on as *const _ as _, 0, rws, 0); }
            GetPerTcpConnectionEStats(&m, TcpConnectionEstatsData, rw, 0, rws, null_mut(), 0, 0, rod, 0, rods)
        } else if let Some(m) = row6(&k.local, &remote) {
            if start { SetPerTcp6ConnectionEStats(&m, TcpConnectionEstatsData, &on as *const _ as _, 0, rws, 0); }
            GetPerTcp6ConnectionEStats(&m, TcpConnectionEstatsData, rw, 0, rws, null_mut(), 0, 0, rod, 0, rods)
        } else { return None };
        (r == 0 && set.EnableCollection).then_some((d.DataBytesOut, d.DataBytesIn))
    }
}

/// Cuts one TCP connection. Windows offers this for IPv4 only.
pub fn close(k: &Key) -> Result<(), String> {
    let Some(mut m) = k.remote.and_then(|r| row4(&k.local, &r)) else { return Err("Windows can only cut IPv4 TCP connections. To stop this one, end its process.".into()) };
    m.Anonymous.dwState = MIB_TCP_STATE_DELETE_TCB as u32;
    match unsafe { SetTcpEntry(&m) } {
        0 => Ok(()),
        // Windows answers 317 when the caller isn't an administrator.
        ERROR_ACCESS_DENIED | ERROR_MR_MID_NOT_FOUND => Err("Closing a connection needs administrator rights.".into()),
        ERROR_NOT_FOUND | ERROR_INVALID_PARAMETER => Err("That connection has already closed.".into()),
        c => Err(format!("Windows refused (error {c}).")),
    }
}

/// Bytes (received, sent) through this PC's real network adapters since it started.
pub fn adapters() -> Option<(u64, u64)> {
    unsafe {
        let mut t: *mut MIB_IF_TABLE2 = null_mut();
        if GetIfTable2(&mut t) != 0 || t.is_null() { return None; }
        let rows = std::slice::from_raw_parts((*t).Table.as_ptr(), (*t).NumEntries as usize);
        // Bit 0: a hardware adapter. Filters and virtual adapters would count the same bytes twice.
        let sum = rows.iter().filter(|r| r.InterfaceAndOperStatusFlags._bitfield & 1 != 0).fold((0u64, 0u64), |a, r| (a.0 + r.InOctets, a.1 + r.OutOctets));
        FreeMibTable(t as _);
        Some(sum)
    }
}

/// Names from Windows' own DNS cache: what programs on this PC actually asked
/// for, which says far more than a reverse lookup. Nothing is sent anywhere.
pub fn cached_names() -> HashMap<IpAddr, String> {
    #[repr(C)] struct Entry { next: *mut Entry, name: *mut u16, kind: u16, _len: u16, _flags: u32 }
    #[link(name = "dnsapi", kind = "raw-dylib")]
    unsafe extern "system" { fn DnsGetCacheDataTable(first: *mut Entry) -> i32; }
    let mut out = HashMap::new();
    unsafe {
        let mut head: Entry = zeroed();
        if DnsGetCacheDataTable(&mut head) == 0 { return out; }
        let mut at = head.next;
        let mut seen = 0;
        while !at.is_null() && seen < 20_000 {
            seen += 1;
            let e = &*at;
            let kind = e.kind;
            if (kind == DNS_TYPE_A || kind == DNS_TYPE_AAAA) && !e.name.is_null() {
                let mut res: *mut DNS_RECORDA = null_mut();
                if DnsQuery_W(e.name, kind, DNS_QUERY_NO_WIRE_QUERY | DNS_QUERY_NO_HOSTS_FILE, null_mut(), &mut res, null_mut()) == 0 {
                    let name = read(e.name);
                    let mut r = res;
                    while !r.is_null() {
                        let ip = match (*r).wType {
                            DNS_TYPE_A => Some(IpAddr::V4(Ipv4Addr::from((*r).Data.A.IpAddress.to_ne_bytes()))),
                            DNS_TYPE_AAAA => Some(IpAddr::V6(Ipv6Addr::from((*r).Data.AAAA.Ip6Address.IP6Byte))),
                            _ => None,
                        };
                        if let Some(ip) = ip { out.insert(ip, name.clone()); }
                        r = (*r).pNext;
                    }
                }
                if !res.is_null() { DnsFree(res as _, DnsFreeRecordList); }
            }
            let next = e.next;
            DnsFree(e.name as _, DnsFreeFlat);
            DnsFree(at as _, DnsFreeFlat);
            at = next;
        }
    }
    out
}

/// Asks this PC's DNS server for an address's name. Slow; call from a worker.
pub fn reverse(ip: IpAddr) -> Option<String> {
    unsafe {
        let mut host = [0u16; 1025];
        let r = match ip {
            IpAddr::V4(a) => {
                let mut s: SOCKADDR_IN = zeroed();
                s.sin_family = AF_INET;
                s.sin_addr.S_un.S_addr = u32::from_ne_bytes(a.octets());
                GetNameInfoW(&s as *const _ as _, size_of::<SOCKADDR_IN>() as i32, host.as_mut_ptr(), 1025, null_mut(), 0, NI_NAMEREQD as i32)
            }
            IpAddr::V6(a) => {
                let mut s: SOCKADDR_IN6 = zeroed();
                s.sin6_family = AF_INET6;
                s.sin6_addr.u.Byte = a.octets();
                GetNameInfoW(&s as *const _ as _, size_of::<SOCKADDR_IN6>() as i32, host.as_mut_ptr(), 1025, null_mut(), 0, NI_NAMEREQD as i32)
            }
        };
        if r != 0 { return None; }
        let n = read(host.as_ptr());
        (!n.is_empty()).then_some(n)
    }
}
/// GetNameInfoW needs Winsock running; Rust starts it on first use.
pub fn start_winsock() { let _ = UdpSocket::bind("127.0.0.1:0"); }

/// Who an address is registered to, straight from the registries (WHOIS, port 43).
pub fn who_owns(ip: IpAddr) -> Result<String, String> {
    use std::{io::{Read, Write}, time::Duration};
    let ask = |server: &str| -> Result<String, String> {
        let fail = |_| format!("Couldn't reach {server}. Check the connection, or whether port 43 is blocked.");
        let addr = (server, 43).to_socket_addrs().map_err(fail)?.next().ok_or_else(|| format!("Couldn't find {server}."))?;
        let mut s = TcpStream::connect_timeout(&addr, Duration::from_secs(6)).map_err(fail)?;
        s.set_read_timeout(Some(Duration::from_secs(8))).ok();
        let q = if server == "whois.arin.net" { format!("n + {ip}\r\n") } else { format!("{ip}\r\n") };
        s.write_all(q.as_bytes()).map_err(fail)?;
        let mut b = vec![];
        s.take(200_000).read_to_end(&mut b).map_err(fail)?;
        Ok(String::from_utf8_lossy(&b).into_owned())
    };
    // Only ever follow a referral to one of the five registries.
    const REGISTRIES: [&str; 5] = ["whois.arin.net", "whois.ripe.net", "whois.apnic.net", "whois.lacnic.net", "whois.afrinic.net"];
    let refer = |t: &str| REGISTRIES.into_iter().find(|r| t.lines().any(|l| { let l = l.to_lowercase(); (l.starts_with("refer") || l.starts_with("whois:") || l.starts_with("referralserver") || l.starts_with("resourcelink")) && l.contains(r) }));
    let first = ask("whois.iana.org")?;
    let server = refer(&first).unwrap_or("whois.arin.net");
    let mut text = ask(server)?;
    if let Some(next) = refer(&text).filter(|n| *n != server) { text = ask(next)?; }
    let clean: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty() && !l.starts_with(['#', '%'])).collect();
    if clean.is_empty() { Err("The registry had nothing on that address.".into()) } else { Ok(clean.join("\n")) }
}
