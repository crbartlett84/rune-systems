//! What Microsoft says about Microsoft 365: Exchange, Teams, SharePoint and the rest.
//!
//! The Azure CLI's sign-in can't ask for this, so it needs an app registration of the company's own. It asks for one
//! permission, to read service health, and only ever as the person who signed in.
use crate::{answer::{Ledger, Read, Spot}, azure::{Az, agent}, watch::{Notice, What, when, words}};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{io::{BufRead, BufReader, Read as _, Write}, net::{TcpListener, TcpStream}, sync::{Mutex, atomic::{AtomicBool, Ordering}}, time::{Duration, Instant}};

pub const PLACE: &str = "Microsoft 365's notices"; const LOGIN: &str = "https://login.microsoftonline.com"; const SCOPE: &str = "openid profile offline_access https://graph.microsoft.com/ServiceHealth.Read.All";
/// Makes the app registration and approves it. For PowerShell, with the Azure CLI signed in.
pub const MAKE: &str = "$id = az ad app create --display-name \"RuneCloud\" --sign-in-audience AzureADMyOrg --is-fallback-public-client true --public-client-redirect-uris http://localhost --query appId -o tsv
az ad app permission add --id $id --api 00000003-0000-0000-c000-000000000000 --api-permissions 55896846-df78-47a7-aa94-8d3d4442ca7f=Scope 37f7f235-527c-4136-accd-4a02d197296e=Scope 14dad69e-099b-42c9-810b-d002981feec1=Scope 7427e0e9-2fba-42fe-b0c0-848c9e6a8182=Scope
az ad sp create --id $id
az ad app permission grant --id $id --api 00000003-0000-0000-c000-000000000000 --scope \"ServiceHealth.Read.All openid profile offline_access\"
\"The application ID is $id\"
";

/// Which app to sign in through, and what's needed to stay signed in.
#[derive(Clone, Default, PartialEq, Serialize, Deserialize)] #[serde(default)] pub struct Link { pub app: String, pub tenant: String, pub who: String, /** Stays signed in after RuneCloud is closed. */ pub hold: bool, renew: Option<String> }
impl std::fmt::Debug for Link { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { write!(f, "Link({}, {}, {}, signed in: {})", self.app, self.tenant, self.who, self.renew.is_some()) } }
impl Link { pub fn signed(&self) -> bool { self.renew.is_some() } /** What may be written down. */ pub fn to_keep(&self) -> Self { Self { renew: self.renew.clone().filter(|_| self.hold), ..self.clone() } } }

/// An application ID is 32 hex digits in five groups.
pub fn app_id(s: &str) -> Option<String> { let s = s.trim().to_lowercase(); let p: Vec<usize> = s.split('-').map(str::len).collect(); (p == [8, 4, 4, 4, 12] && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-')).then_some(s) }
const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
fn text64(b: &[u8]) -> String { let mut o = String::new(); for c in b.chunks(3) { let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32; for i in 0..=c.len() { o.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char); } } o }
fn from64(s: &str) -> Option<Vec<u8>> { let (mut o, mut n, mut k) = (vec![], 0u32, 0); for c in s.trim_end_matches('=').bytes() { n = n << 6 | ABC.iter().position(|a| *a == c)? as u32; k += 6; if k >= 8 { k -= 8; o.push((n >> k) as u8); n &= (1 << k) - 1; } } Some(o) }
#[cfg(windows)] fn chance() -> Result<[u8; 32], String> { use windows_sys::Win32::Security::Cryptography::*; let mut b = [0u8; 32]; if unsafe { BCryptGenRandom(std::ptr::null_mut(), b.as_mut_ptr(), 32, BCRYPT_USE_SYSTEM_PREFERRED_RNG) } == 0 { Ok(b) } else { Err("Windows gave no random numbers.".into()) } }
#[cfg(not(windows))] fn chance() -> Result<[u8; 32], String> { let mut b = [0u8; 32]; std::fs::File::open("/dev/urandom").and_then(|mut f| f.read_exact(&mut b)).map_err(|e| e.to_string())?; Ok(b) }
fn safe(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-._~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }
fn clear(s: &str) -> String { let b = s.as_bytes(); let (mut o, mut i) = (vec![], 0); while i < b.len() { match b[i] { b'+' => o.push(b' '), b'%' if let Some(n) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) => { o.push(n); i += 2; } c => o.push(c) } i += 1; } String::from_utf8_lossy(&o).into_owned() }
fn asked(q: &str, k: &str) -> Option<String> { q.split('&').find_map(|p| p.strip_prefix(k)?.strip_prefix('=')).map(clear) }

/// Microsoft's reasons, in plain words.
fn plain(e: &str) -> String {
    let has = |l: &[&str]| l.iter().any(|c| e.contains(&format!("AADSTS{c}"))); let said: String = e.lines().next().unwrap_or("").chars().take(300).collect();
    if has(&["65001", "90094", "90095", "65004"]) { "Nobody with the right role has approved the app's permission yet. A Cloud Application Administrator can, in Entra.".into() }
    else if has(&["700016"]) { "This company has no app with that ID. Check it was copied from the Application (client) ID, in the same company.".into() }
    else if has(&["50011"]) { "The app doesn't have http://localhost as a redirect address. Add it in Entra, under Authentication, as a mobile and desktop application.".into() }
    else if has(&["7000218"]) { "The app doesn't allow public client flows. Turn that on in Entra, under Authentication.".into() }
    else if has(&["50105"]) { "The app only lets in people who've been assigned to it, and this account isn't one.".into() }
    else if has(&["53000", "53001", "53003", "530003"]) { format!("One of your company's Conditional Access rules stopped it. Microsoft's words: {said}") }
    else if e.starts_with("access_denied") { "The sign-in was turned down.".into() } else { format!("Microsoft's words: {said}") }
}

/// The way in to Microsoft 365. What it holds is only written down if someone asked for that.
pub struct Door { login: String, link: Mutex<Link>, live: Mutex<Option<(String, Instant)>>, /** The link changed, so what's on this PC is out of date. */ pub moved: AtomicBool }
impl Door {
    pub fn new(link: Link) -> Self { Self::at(LOGIN, link) }
    /// Tests only: signs in somewhere else.
    pub fn at(login: &str, link: Link) -> Self { Self { login: login.into(), link: Mutex::new(link), live: Mutex::default(), moved: AtomicBool::new(false) } }
    pub fn link(&self) -> Link { self.link.lock().unwrap().clone() }
    /// Whether to stay signed in on this PC. Turning it off takes effect at once.
    pub fn hold(&self, on: bool) { let mut l = self.link.lock().unwrap(); if l.hold != on && l.app != "" { l.hold = on; self.moved.store(true, Ordering::Relaxed); } }
    pub fn forget(&self) { *self.live.lock().unwrap() = None; *self.link.lock().unwrap() = Link::default(); }
    fn trade(&self, app: &str, tenant: &str, form: &[(&str, &str)]) -> Result<Value, String> {
        let mut f = vec![("client_id", app), ("scope", SCOPE)]; f.extend_from_slice(form); let mut r = agent().post(format!("{}/{tenant}/oauth2/v2.0/token", self.login)).send_form(f).map_err(|e| crate::azure::unreached(e).why)?;
        let ok = r.status().is_success(); let v: Value = r.body_mut().with_config().limit(1 << 20).read_json().map_err(|_| "Microsoft's answer made no sense.")?; if ok && v["access_token"].is_string() { Ok(v) } else { Err(format!("{}: {}", v["error"].as_str().unwrap_or("error"), v["error_description"].as_str().unwrap_or("Microsoft gave no reason."))) }
    }
    fn took(&self, v: &Value) -> String { let t = v["access_token"].as_str().unwrap_or("").to_string(); let s = v["expires_in"].as_u64().unwrap_or(3600).clamp(120, 86_400); *self.live.lock().unwrap() = Some((t.clone(), Instant::now() + Duration::from_secs(s - 60))); t }
    /// A token to read with. It's renewed when it runs out.
    pub fn token(&self) -> Result<String, String> {
        if let Some((t, till)) = &*self.live.lock().unwrap() && Instant::now() < *till { return Ok(t.clone()); }
        let l = self.link(); let Some(r) = l.renew.as_deref() else { return Err("Sign in to Microsoft 365 on the Watch page.".into()) };
        match self.trade(&l.app, &l.tenant, &[("grant_type", "refresh_token"), ("refresh_token", r)]) {
            Ok(v) => { if let Some(n) = v["refresh_token"].as_str() { let mut m = self.link.lock().unwrap(); if m.renew != l.renew { return Err("The sign-in changed.".into()); } m.renew = Some(n.into()); self.moved.store(true, Ordering::Relaxed); } Ok(self.took(&v)) }
            // Only a sign-in that's really over is dropped. A bad connection isn't.
            Err(e) if e.starts_with("invalid_grant") || e.starts_with("interaction_required") => { let mut m = self.link.lock().unwrap(); if m.renew == l.renew { m.renew = None; self.moved.store(true, Ordering::Relaxed); } Err(format!("Microsoft wants you to sign in again. {}", plain(&e))) }
            Err(e) => Err(if e.contains("AADSTS") { plain(&e) } else { e }),
        }
    }
    /// Signs someone in with their own browser. `show` opens the page. What comes back goes to this PC only.
    pub fn sign_in(&self, app: &str, tenant: &str, hold: bool, stop: &AtomicBool, show: impl FnOnce(&str)) -> Result<(), String> {
        let app = app_id(app).ok_or("That isn't an application ID. It looks like 1b2c3d4e-0000-0000-0000-000000000000.")?; if tenant.is_empty() || !tenant.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)) { return Err("Read Azure first, so RuneCloud knows which company this is.".into()); }
        let ear = TcpListener::bind("127.0.0.1:0").map_err(|e| format!("RuneCloud couldn't wait for the browser: {e}"))?; ear.set_nonblocking(true).map_err(|e| e.to_string())?; let back = format!("http://localhost:{}", ear.local_addr().map_err(|e| e.to_string())?.port());
        let (proof, state) = (text64(&chance()?), text64(&chance()?)); let half = text64(&Sha256::digest(proof.as_bytes()));
        show(&format!("{}/{tenant}/oauth2/v2.0/authorize?client_id={app}&response_type=code&response_mode=query&prompt=select_account&redirect_uri={}&scope={}&state={state}&code_challenge={half}&code_challenge_method=S256", self.login, safe(&back), safe(SCOPE)));
        let code = hear(&ear, &state, stop, Duration::from_secs(300))?; if stop.load(Ordering::Relaxed) { return Err(String::new()); }
        let v = self.trade(&app, tenant, &[("grant_type", "authorization_code"), ("code", &code), ("redirect_uri", &back), ("code_verifier", &proof)]).map_err(|e| if e.contains("AADSTS") { plain(&e) } else { e })?;
        // It came straight from Microsoft, so its name can be believed.
        let who = v["id_token"].as_str().and_then(|t| from64(t.split('.').nth(1)?)).and_then(|b| serde_json::from_slice::<Value>(&b).ok()).and_then(|c| c["preferred_username"].as_str().map(String::from)).unwrap_or_default();
        *self.link.lock().unwrap() = Link { app, tenant: tenant.into(), who, hold, renew: v["refresh_token"].as_str().map(String::from) }; self.took(&v); self.moved.store(true, Ordering::Relaxed); Ok(())
    }
}
/// Waits for the browser to come back with a code. Anything without the right state is ignored.
fn hear(ear: &TcpListener, state: &str, stop: &AtomicBool, most: Duration) -> Result<String, String> {
    let end = Instant::now() + most; loop {
        if stop.load(Ordering::Relaxed) { return Err(String::new()); } if Instant::now() > end { return Err("Nobody finished the sign-in within five minutes.".into()); }
        let Ok((s, _)) = ear.accept() else { std::thread::sleep(Duration::from_millis(60)); continue }; let Some(q) = ask(&s) else { continue }; if asked(&q, "state").as_deref() != Some(state) { reply(s, "404 Not Found", "There's nothing here."); continue; }
        if let Some(c) = asked(&q, "code") { reply(s, "200 OK", "You're signed in. Close this and go back to RuneCloud."); return Ok(c); }
        let e = format!("{}: {}", asked(&q, "error").unwrap_or_default(), asked(&q, "error_description").unwrap_or_default()); reply(s, "200 OK", "That didn't work. RuneCloud says why."); return Err(plain(&e));
    }
}
fn ask(s: &TcpStream) -> Option<String> { s.set_nonblocking(false).ok()?; s.set_read_timeout(Some(Duration::from_secs(2))).ok()?; let mut r = BufReader::new(s.take(32 << 10)); let mut l = String::new(); r.read_line(&mut l).ok()?; loop { let mut h = String::new(); if r.read_line(&mut h).ok()? == 0 || h.trim().is_empty() { break; } } Some(l.strip_prefix("GET /?")?.split(' ').next()?.to_string()) }
fn reply(mut s: TcpStream, code: &str, say: &str) { let b = format!("<!doctype html><meta charset=utf-8><title>RuneCloud</title><body style=\"background:#05080f;color:#e8edf5;font:18px 'Segoe UI',sans-serif;display:grid;place-items:center;height:90vh\"><p>{say}"); write!(s, "HTTP/1.1 {code}\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nConnection: close\r\n\r\n{b}", b.len()).ok(); }

/// Everything open now, and what was closed in the last week. `z` has to be signed in through the door.
pub fn notices(z: &Az, now: i64) -> (Vec<Notice>, Vec<Read>) {
    let mut l = Ledger::default(); let mut o: Vec<Notice> = vec![]; let week = jiff::Timestamp::from_second(now - 7 * 86_400).map_or(String::new(), |t| t.strftime("%Y-%m-%dT%H:%M:%SZ").to_string());
    for (id, name, q) in [("office", "Open now", "isResolved%20eq%20false".to_string()), ("office-week", "Closed in the last week", format!("lastModifiedDateTime%20ge%20{week}"))] {
        for r in l.open(Spot::new(PLACE, name, id).fix("A role in Entra like Service Support Administrator, for whoever signs in."), z.graph(&format!("/v1.0/admin/serviceAnnouncement/issues?$filter={q}"))) { if let Some(n) = notice(&r) && !o.iter().any(|x| x.id == n.id) { o.push(n); } }
    }
    (o, l.close())
}
fn notice(r: &Value) -> Option<Notice> {
    let t = |k: &str| r[k].as_str().unwrap_or("").trim().to_string(); let id = t("id"); if id.is_empty() { return None; } let post = r["posts"].as_array().into_iter().flatten().max_by_key(|p| when(&p["createdDateTime"])).and_then(|p| p["description"]["content"].as_str()).unwrap_or("");
    // Posts have headings. What's happening now is the part worth having beside what it does to people.
    let now = part(post, "Current status:"); let next = part(post, "Next update by:"); let mut text = words(&t("impactDescription")); for (h, s) in [("Now", now), ("Next update", next)] { if let Some(s) = s { text += &format!("{}{h}: {s}", if text.is_empty() { "" } else { "\n\n" }); } }
    let kind = if t("classification").eq_ignore_ascii_case("incident") { What::Outage } else { What::Advice }; let service = Some(t("service")).filter(|s| !s.is_empty()).unwrap_or_else(|| "Microsoft 365".into());
    Some(Notice { id, kind, title: words(&t("title")), text, on: r["isResolved"] != true, from: when(&r["startDateTime"]), to: when(&r["endDateTime"]), updated: when(&r["lastModifiedDateTime"]), service, ..Default::default() })
}
/// The text under one heading, up to the next line that looks like a heading.
fn part(post: &str, head: &str) -> Option<String> {
    let p = post.replace("<br>", "\n").replace("<br/>", "\n").replace("<br />", "\n").replace("</p>", "\n"); let s = p.split_once(head)?.1; let mut o = vec![]; for l in s.lines() { let l = words(l); if !o.is_empty() && l.split_once(':').is_some_and(|(h, _)| h.len() < 32 && h.starts_with(|c: char| c.is_ascii_uppercase()) && !h.contains('.')) { break; } if !l.is_empty() { o.push(l); } } let s = o.join(" "); (!s.is_empty()).then(|| s.chars().take(900).collect())
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn letters() { for s in ["", "a", "ab", "abc", "Rune?>~"] { assert_eq!(from64(&text64(s.as_bytes())).unwrap(), s.as_bytes()); } assert_eq!(text64(&[251, 255]), "-_8"); assert_eq!(clear("a%20b+c%2"), "a b c%2"); assert_eq!(app_id(" 1B2C3D4E-0000-0000-0000-00000000000f ").unwrap(), "1b2c3d4e-0000-0000-0000-00000000000f"); assert!(app_id("contoso").is_none());
        // The example in the standard, RFC 7636.
        assert_eq!(text64(&Sha256::digest(b"dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk")), "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"); }
    #[test] fn headings() { let p = "Title: Slow mail\n\nUser impact: Mail is slow.\n\nCurrent status: We're looking at logs.\n\nIt may take a while: we'll say.\n\nScope of impact: Some.\n\nNext update by: Friday, January 1, 2027, at 5:00 PM UTC"; assert_eq!(part(p, "Current status:").unwrap(), "We're looking at logs."); assert_eq!(part(p, "Next update by:").unwrap(), "Friday, January 1, 2027, at 5:00 PM UTC"); assert!(part(p, "Root cause:").is_none()); }
    #[test] fn keeps_quiet() { let l = Link { app: "a".into(), renew: Some("very secret".into()), ..Default::default() }; assert!(!format!("{l:?}").contains("secret")); assert!(!l.to_keep().signed()); let d = Door::new(Link { hold: true, ..l }); assert!(d.link().to_keep().signed()); d.hold(false); assert!(d.moved.load(Ordering::Relaxed) && !d.link().to_keep().signed()); }
}
