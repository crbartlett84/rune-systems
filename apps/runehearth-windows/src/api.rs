//! Talks to a RuneHearth server. The addresses are in RuneHearth's API.md.
use serde_json::{Value, json};
use std::{io::{BufRead, BufReader, Read}, net::IpAddr, sync::{Arc, atomic::{AtomicU64, Ordering::SeqCst}, mpsc::Sender}, thread, time::{Duration, Instant}};
use ureq::{Agent, ResponseExt, tls::{RootCerts, TlsConfig, TlsProvider}};

#[derive(Debug, Clone, PartialEq)]
pub enum Fail {
    /// The sign-in has ended.
    SignedOut,
    /// Nobody answered, and why.
    Away(String),
    /// The server said no, in words to show.
    Said(String),
}
impl Fail { pub fn words(&self) -> String { match self { Fail::SignedOut => "You've been signed out.".into(), Fail::Away(m) | Fail::Said(m) => m.clone() } } }

fn agent(hops: u32) -> Agent {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder().tls_config(tls).http_status_as_error(false).max_redirects(hops).max_redirects_will_error(false).timeout_connect(Some(Duration::from_secs(8))).timeout_recv_response(Some(Duration::from_secs(30))).user_agent(concat!("RuneHearth for Windows ", env!("CARGO_PKG_VERSION"))).build().into()
}
fn away(e: ureq::Error) -> Fail {
    use std::io::ErrorKind::*;
    Fail::Away(match e {
        ureq::Error::HostNotFound => "There's no server by that name.".into(), ureq::Error::Timeout(_) => "The server took too long to answer.".into(),
        ureq::Error::Io(e) if matches!(e.kind(), ConnectionRefused | ConnectionReset | ConnectionAborted) => "Nothing is answering at that address.".into(),
        ureq::Error::Io(e) if matches!(e.kind(), HostUnreachable | NetworkUnreachable | TimedOut | WouldBlock) => "That address can't be reached from here.".into(),
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed => "The server can't be reached.".into(), ureq::Error::Tls(_) | ureq::Error::NativeTls(_) => "This PC doesn't trust that server's certificate.".into(),
        ureq::Error::BadUri(_) | ureq::Error::Http(_) => "That isn't an address.".into(), e => format!("The server can't be reached: {e}"),
    })
}

/// Whether an address can only be at home, where plain http is normal.
fn at_home(host: &str) -> bool {
    let h = host.trim_matches(['[', ']']).to_lowercase();
    match h.parse::<IpAddr>() {
        Ok(IpAddr::V4(a)) => a.is_private() || a.is_loopback() || a.is_link_local() || (a.octets()[0] == 100 && a.octets()[1] & 0xc0 == 64),
        Ok(IpAddr::V6(a)) => a.is_loopback() || a.segments()[0] & 0xfe00 == 0xfc00 || a.segments()[0] & 0xffc0 == 0xfe80,
        Err(_) => !h.contains('.') || [".local", ".lan", ".home", ".internal", ".home.arpa", ".localdomain", ".localhost"].iter().any(|e| h.ends_with(e)),
    }
}
/// What someone probably meant by an address, best first. A public address is never tried without https unless they
/// typed http:// themselves, so a password can't leak because https was blocked.
pub fn guesses(typed: &str) -> Vec<String> {
    let t = typed.trim().split(['#', '?']).next().unwrap_or("").trim_end_matches('/'); let low = t.to_lowercase();
    if t.is_empty() || t.contains(char::is_whitespace) { return vec![]; }
    if low.starts_with("https://") || low.starts_with("http://") { return if t.contains("@") { vec![] } else { vec![t.into()] }; }
    if t.contains("://") || t.contains('@') { return vec![]; }
    let spot = t.split('/').next().unwrap_or(""); let host = if spot.starts_with('[') { spot.split(']').next().unwrap_or("") } else { spot.split(':').next().unwrap_or("") };
    let (s, p) = (format!("https://{t}"), format!("http://{t}"));
    if !at_home(host) { vec![s] } else if host.parse::<IpAddr>().is_ok() || spot.len() > host.len() + 1 { vec![p, s] } else { vec![s, p] }
}

/// Finds the server someone typed: where it really is, and whether nobody has an account there yet.
pub fn find(typed: &str) -> Result<(String, bool), Fail> {
    let all = guesses(typed); if all.is_empty() { return Err(Fail::Said("Type where RuneHearth is, like home.example.com or 192.168.1.20:8080.".into())); }
    let a = agent(4); let mut last = None;
    for g in &all {
        match a.get(format!("{g}/api/v1/start")).call() {
            Ok(mut r) => {
                let end = r.get_uri().to_string(); let v: Value = r.body_mut().with_config().limit(1 << 20).read_json().unwrap_or(Value::Null);
                if v["app"] != "RuneHearth" { last = Some(Fail::Said("Something answers there, but it isn't RuneHearth.".into())); continue; }
                let base = end.strip_suffix("/api/v1/start").unwrap_or(g);
                // A public server that sends us from https to http isn't one to give a password to.
                if g.starts_with("https://") && !base.starts_with("https://") { last = Some(Fail::Said("That server sends people to an address without https. Type the address it should use.".into())); continue; }
                return Ok((base.into(), v["new"] == true));
            }
            // A refusal from the first guess says less than an answer from the second.
            Err(e) => if last.is_none() { last = Some(away(e)) },
        }
    }
    Err(last.unwrap_or(Fail::Away("The server can't be reached.".into())))
}

#[derive(Clone)]
pub struct Server { pub base: String, token: String, a: Agent }
impl Server {
    pub fn new(base: &str, token: &str) -> Self { Self { base: base.into(), token: token.into(), a: agent(0) } }
    pub fn token(&self) -> &str { &self.token }
    /// Signs in and gives back who that is.
    pub fn sign_in(base: &str, name: &str, password: &str, device: &str) -> Result<(Self, Value), Fail> {
        let mut s = Self::new(base, ""); let v = match s.ask("POST", "sign-in", Some(&json!({ "name": name, "password": password, "device": device }))) { Err(Fail::SignedOut) => return Err(Fail::Said("That name and password don't match.".into())), r => r? };
        s.token = v["token"].as_str().ok_or_else(|| Fail::Said("The server's answer didn't make sense. It may need updating.".into()))?.into(); Ok((s, v["me"].clone()))
    }
    fn url(&self, path: &str) -> String { format!("{}/api/v1/{path}", self.base) }
    fn read(&self, r: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<Value, Fail> {
        let mut r = r.map_err(away)?; let code = r.status().as_u16(); let v: Result<Value, _> = r.body_mut().with_config().limit(64 << 20).read_json();
        let said = |v: &Value| v["error"].as_str().map(str::to_string);
        match (code, v) {
            (200..=299, Ok(v)) => Ok(v),
            (200..=299, Err(_)) => Err(Fail::Away("The server's answer was cut off.".into())),
            // A sign-in page in front of the server also says 401, so only believe RuneHearth's own.
            (401, Ok(v)) if self.token.is_empty() => Err(said(&v).map_or(Fail::SignedOut, Fail::Said)), (401, Ok(_)) => Err(Fail::SignedOut),
            (300..=399, _) => Err(Fail::Away("Something in front of the server wants a sign-in of its own.".into())),
            (502..=504, _) => Err(Fail::Away("The server is starting or stopped.".into())),
            (_, Ok(v)) => Err(Fail::Said(said(&v).unwrap_or_else(|| format!("The server said no (error {code}).")))), (_, Err(_)) => Err(Fail::Away(format!("The server's answer didn't make sense (error {code})."))),
        }
    }
    pub fn ask(&self, how: &str, path: &str, body: Option<&Value>) -> Result<Value, Fail> {
        let auth = format!("Bearer {}", self.token); let u = self.url(path);
        let sign = |k: &'static str| if self.token.is_empty() { ("x-rune", "1".to_string()) } else { (k, auth.clone()) }; let (k, v) = sign("Authorization");
        let none = json!({}); let r = match how { "GET" => self.a.get(&u).header(k, v).call(), "PATCH" => self.a.patch(&u).header(k, v).send_json(body.unwrap_or(&none)), _ => self.a.post(&u).header(k, v).send_json(body.unwrap_or(&none)) }; self.read(r)
    }
    pub fn get(&self, path: &str) -> Result<Value, Fail> { self.ask("GET", path, None) }
    /// Sends one file and gives back its id.
    pub fn upload(&self, file: &std::path::Path) -> Result<String, Fail> {
        let name = file.file_name().unwrap_or_default().to_string_lossy().into_owned(); let f = std::fs::File::open(file).map_err(|e| Fail::Said(format!("{name} couldn't be read: {e}")))?;
        let r = self.a.post(self.url(&format!("files?name={}", quote(&name)))).header("Authorization", format!("Bearer {}", self.token)).header("Content-Type", "application/octet-stream").send(f);
        self.read(r)?["id"].as_str().map(str::to_string).ok_or_else(|| Fail::Said(format!("{name} didn't arrive.")))
    }
    /// A file's bytes, up to `most` of them.
    pub fn bytes(&self, path: &str, most: u64) -> Result<Vec<u8>, Fail> {
        let mut r = self.a.get(self.url(path)).header("Authorization", format!("Bearer {}", self.token)).call().map_err(away)?; if r.status() != 200 { return Err(Fail::Said("That file isn't there any more.".into())); }
        r.body_mut().with_config().limit(most).read_to_vec().map_err(|_| Fail::Away("The file was cut off.".into()))
    }
    /// Saves a file, giving it another name if one is already there.
    pub fn save(&self, id: &str, name: &str, dir: &std::path::Path) -> Result<std::path::PathBuf, Fail> {
        let mut r = self.a.get(self.url(&format!("files/{id}"))).header("Authorization", format!("Bearer {}", self.token)).call().map_err(away)?; if r.status() != 200 { return Err(Fail::Said("That file isn't there any more.".into())); }
        let bad = |e: std::io::Error| Fail::Said(format!("It couldn't be saved: {e}")); let (mut f, p) = fresh(dir, &safe_name(name)).map_err(bad)?;
        let done = std::io::copy(&mut r.body_mut().with_config().limit(u64::MAX).reader(), &mut f); drop(f); if let Err(e) = done { std::fs::remove_file(&p).ok(); return Err(bad(e)); } Ok(p)
    }
}
/// A name Windows will take, whatever another device called the file.
pub fn safe_name(n: &str) -> String {
    let t: String = n.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).take(120).collect(); let t = t.trim().trim_end_matches(['.', ' ']); let stem = t.split('.').next().unwrap_or("").trim_end().to_uppercase();
    let taken = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str()) || (stem.len() == 4 && (stem.starts_with("COM") || stem.starts_with("LPT")) && stem.ends_with(|c: char| c.is_ascii_digit())); if t.is_empty() { "file".into() } else if taken { format!("_{t}") } else { t.into() }
}
fn fresh(dir: &std::path::Path, name: &str) -> std::io::Result<(std::fs::File, std::path::PathBuf)> {
    let (stem, end) = match name.rfind('.') { Some(i) if i > 0 => name.split_at(i), _ => (name, "") };
    for n in 1..1000 { let p = dir.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){end}") }); match std::fs::File::create_new(&p) { Ok(f) => return Ok((f, p)), Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {} Err(e) => return Err(e) } } Err(std::io::ErrorKind::AlreadyExists.into())
}
/// For the query part of an address.
pub fn quote(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

#[derive(Debug, Clone, PartialEq)]
pub enum News { /** Connected, perhaps after missing something. */ Here, Gone(Fail), Change { board: i64, item: i64 }, Chat(i64), Timers, Note { title: String, text: String, to: String, tag: String } }
/// Reads server-sent events, and stops when they do.
pub fn events(r: impl Read, mut each: impl FnMut(News) -> bool) {
    let mut r = BufReader::new(r); let (mut kind, mut data, mut line) = (String::new(), String::new(), vec![]);
    loop {
        line.clear(); match (&mut r).take(1 << 20).read_until(b'\n', &mut line) { Ok(0) | Err(_) => return, Ok(_) => {} }
        let l = String::from_utf8_lossy(&line); let l = l.trim_end_matches(['\n', '\r']);
        if l.is_empty() {
            let v: Value = serde_json::from_str(&data).unwrap_or(Value::Null); let n = |k: &str| v[k].as_i64().unwrap_or(0); let t = |k: &str| v[k].as_str().unwrap_or("").to_string();
            let e = match kind.as_str() { "change" => Some(News::Change { board: n("board"), item: n("item") }), "chat" => Some(News::Chat(n("chat"))), "timers" => Some(News::Timers), "note" => Some(News::Note { title: t("title"), text: t("text"), to: t("to"), tag: t("tag") }), _ => None };
            kind.clear(); data.clear(); if let Some(e) = e && !each(e) { return; }
        } else if let Some(k) = l.strip_prefix("event:") { kind = k.trim().into(); } else if let Some(d) = l.strip_prefix("data:") { if !data.is_empty() { data.push('\n'); } data.push_str(d.strip_prefix(' ').unwrap_or(d)); if data.len() > 1 << 20 { return; } }
    }
}
/// Stays connected until `now` moves on from `turn`. Every event carries its turn, so an old connection can't speak for a new one.
pub fn listen(s: Server, turn: u64, now: Arc<AtomicU64>, tx: Sender<(u64, News)>) {
    thread::spawn(move || {
        let mut wait = 1; let mine = || now.load(SeqCst) == turn;
        while mine() {
            let began = Instant::now();
            // Starting afresh now and then means a connection that died silently is noticed.
            let r = s.a.get(s.url("live")).config().timeout_recv_body(Some(Duration::from_secs(300))).build().header("Authorization", format!("Bearer {}", s.token)).call();
            let why = match r {
                Ok(r) if r.status() == 200 => { if tx.send((turn, News::Here)).is_err() { return; } events(r.into_body().into_reader(), |e| mine() && tx.send((turn, e)).is_ok()); None }
                r => Some(match s.read(r) { Err(f) => f, Ok(_) => Fail::Away("The server can't be reached.".into()) }),
            };
            if !mine() { return; } if let Some(f) = why { let out = f == Fail::SignedOut; if tx.send((turn, News::Gone(f))).is_err() || out { return; } }
            if began.elapsed() > Duration::from_secs(20) { wait = 1; } else { for _ in 0..wait * 4 { thread::sleep(Duration::from_millis(250)); if !mine() { return; } } wait = (wait * 2).min(20); }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn addresses() {
        assert_eq!(guesses("home.example.com"), ["https://home.example.com"]); assert_eq!(guesses("home.example.com:8443/"), ["https://home.example.com:8443"]); assert_eq!(guesses("http://home.example.com"), ["http://home.example.com"]);
        assert_eq!(guesses("192.168.1.20:8080"), ["http://192.168.1.20:8080", "https://192.168.1.20:8080"]); assert_eq!(guesses("tower:8080")[0], "http://tower:8080"); assert_eq!(guesses("hearth.lan"), ["https://hearth.lan", "http://hearth.lan"]); assert_eq!(guesses("[fd00::1]:8080")[0], "http://[fd00::1]:8080"); assert_eq!(guesses("8.8.8.8"), ["https://8.8.8.8"]);
        assert_eq!(guesses("https://x.ca/hearth/#board-3"), ["https://x.ca/hearth"]); assert_eq!(guesses("100.80.1.2")[0], "http://100.80.1.2"); for bad in ["", "  ", "my home", "ftp://x", "me@x.ca", "https://a@b.ca"] { assert!(guesses(bad).is_empty(), "{bad}"); }
    }
    #[test] fn live() {
        let mut v = vec![]; events(&b": hello\n\nevent: change\ndata: {\"board\":3,\"item\":12}\n\nevent: note\r\ndata: {\"title\":\"Ann in Home\",\"text\":\"Dinner\",\"to\":\"chat-1\",\"tag\":\"chat-1\"}\r\n\r\nevent: later\ndata: {}\n\nevent: timers\ndata: {}\n\nevent: chat\ndata: {\"chat\":1}"[..], |e| { v.push(e); true });
        assert_eq!(v, [News::Change { board: 3, item: 12 }, News::Note { title: "Ann in Home".into(), text: "Dinner".into(), to: "chat-1".into(), tag: "chat-1".into() }, News::Timers]);
    }
    #[test] fn names() { for (a, b) in [("a/b:c.jpg", "a_b_c.jpg"), ("..\\..\\x.exe", ".._.._x.exe"), ("con.txt", "_con.txt"), ("  ", "file"), ("x. .", "x"), ("COM1", "_COM1"), ("común.pdf", "común.pdf")] { assert_eq!(safe_name(a), b); } assert_eq!(quote("a b&c.é"), "a%20b%26c.%C3%A9"); }
}
