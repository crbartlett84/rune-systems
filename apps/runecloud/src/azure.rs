//! Asks Azure things. Every call here only reads.
use crate::{answer::{Answer, How, Trouble}, tools::{self, Kind, Sign}};
use serde_json::{Value, json};
use std::{collections::HashMap, process::Command, sync::Mutex, thread, time::Duration};
use ureq::{Agent, tls::{RootCerts, TlsConfig, TlsProvider}};

pub const ARM: &str = "https://management.azure.com"; pub const GRAPH: &str = "https://graph.microsoft.com"; pub const VAULT: &str = "https://vault.azure.net"; const LOGS: &str = "https://api.loganalytics.io"; const STORAGE: &str = "https://storage.azure.com/";

pub const NO_CLI: &str = "The Azure CLI isn't on this PC. Setup can install it."; pub const NOBODY: &str = "Nobody is signed in.";

/// Runs the Azure CLI, which holds the sign-in. RuneCloud never sees a password or keeps a token.
fn az(args: &[&str]) -> Result<Value, String> {
    let mut c = tools::command(Kind::Azure).ok_or(NO_CLI)?; let t = std::time::Instant::now(); let o = c.args(args).args(["--only-show-errors", "-o", "json"]).output().map_err(|e| format!("The Azure CLI wouldn't start: {e}"))?; crate::logs::say(if o.status.success() { crate::logs::Level::Info } else { crate::logs::Level::Warn }, "az", &format!("{} ended with {} in {} ms{}", args.join(" "), o.status.code().unwrap_or(-1), t.elapsed().as_millis(), if o.status.success() { String::new() } else { format!(". It said: {}", String::from_utf8_lossy(&o.stderr).chars().take(600).collect::<String>()) }));
    // It runs through a batch file, which can lose the exit code, so an answer is only an answer if it can be read.
    let v = serde_json::from_slice(&o.stdout); if o.status.success() && let Ok(v) = v { return Ok(v); } if o.status.success() && o.stderr.iter().all(u8::is_ascii_whitespace) { return Err("The Azure CLI's answer made no sense.".into()); }
    let e = String::from_utf8_lossy(&o.stderr); let e = e.trim().trim_start_matches("ERROR:").trim(); Err(if e.contains("az login") && !e.contains("AADSTS") { NOBODY.into() } else { e.lines().next().unwrap_or("The Azure CLI failed.").chars().take(400).collect() })
}
#[derive(Debug, Clone, Default, PartialEq)] pub struct Who { pub name: String, pub tenant: String, pub tenant_name: String }
/// A token for something other than Azure itself, like Azure DevOps.
pub fn token_for(what: &str) -> Result<String, String> { az(&["account", "get-access-token", "--resource", what])?["accessToken"].as_str().map(String::from).ok_or_else(|| "The Azure CLI gave no token.".into()) }
/// Who the Azure CLI is signed in as.
pub fn who() -> Result<Who, String> { reads(&az(&["account", "show"])?) }
fn reads(v: &Value) -> Result<Who, String> { let t = |a: &Value| a.as_str().unwrap_or("").to_string(); match v["environmentName"].as_str() { None | Some("AzureCloud") => {} Some(c) => return Err(format!("The Azure CLI is set to {c}. RuneCloud only works with the public Azure cloud so far.")) } Ok(Who { name: t(&v["user"]["name"]), tenant: t(&v["tenantId"]), tenant_name: t(&v["tenantDisplayName"]) }) }
/// The Azure CLI goes on naming someone long after the sign-in ran out, so this asks for a token to be sure.
pub fn signed() -> Sign {
    let w = match who() { Ok(w) => w, Err(e) if e == NOBODY => return Sign::Out, Err(e) => return Sign::Trouble(e) };
    match az(&["account", "get-access-token", "--resource", ARM]) { Ok(v) if v["accessToken"].is_string() => Sign::In(w), Ok(_) => Sign::Trouble("The Azure CLI gave no token.".into()), Err(why) => Sign::Stale { who: w, why } }
}
/// Signs the Azure CLI out, for every program that uses it.
pub fn sign_out() -> Result<(), String> { let mut c = tools::command(Kind::Azure).ok_or(NO_CLI)?; match c.arg("logout").output() { Ok(o) if o.status.success() => Ok(()), Ok(o) => Err(String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or("The Azure CLI couldn't sign out.").into()), Err(e) => Err(e.to_string()) } }
/// Opens Microsoft's own sign-in. It needs a window of its own, because it can ask questions there.
pub fn sign_in(tenant: &str) -> Result<(), String> {
    let mut c = Command::new(tools::find(Kind::Azure).ok_or(NO_CLI)?); c.arg("login"); if !tenant.is_empty() { if !tenant.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)) { return Err("That isn't a tenant.".into()); } c.args(["--tenant", tenant]); } c.env("AZURE_CORE_LOGIN_EXPERIENCE_V2", "off");
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x10); }
    match c.status() { Ok(s) if s.success() => Ok(()), Ok(_) => Err("The sign-in was closed or didn't work.".into()), Err(e) => Err(e.to_string()) }
}

/// A subscription the Azure CLI can get into, in any tenant it's signed in to.
#[derive(Debug, Clone, Default, PartialEq)] pub struct Side { pub sub: String, pub name: String, pub tenant: String, pub tenant_name: String, pub who: String }
pub fn sides() -> Result<Vec<Side>, String> { Ok(sided(&az(&["account", "list", "--all"])?)) }
pub fn sided(v: &Value) -> Vec<Side> { let t = |v: &Value| v.as_str().unwrap_or("").to_string(); let mut o: Vec<Side> = v.as_array().into_iter().flatten().filter(|s| s["state"] == "Enabled" && s["environmentName"].as_str().is_none_or(|e| e == "AzureCloud") && s["id"] != s["tenantId"]).map(|s| Side { sub: t(&s["id"]), name: t(&s["name"]), tenant: t(&s["tenantId"]), tenant_name: [&s["tenantDisplayName"], &s["tenantDefaultDomain"]].into_iter().find_map(|n| n.as_str().filter(|n| !n.is_empty())).unwrap_or("").into(), who: t(&s["user"]["name"]) }).collect(); o.sort_by_key(|s| (s.tenant.clone(), s.name.to_lowercase())); o }
/// Signs in to a second tenant, and leaves the Azure CLI on the subscription it was on.
pub fn sign_in_also(tenant: &str) -> Result<(), String> { let was = az(&["account", "show"])?["id"].as_str().unwrap_or("").to_string(); let r = sign_in(tenant); if !was.is_empty() { az_quiet(&["account", "set", "--subscription", &was])?; } r }
fn az_quiet(a: &[&str]) -> Result<(), String> { let mut c = tools::command(Kind::Azure).ok_or(NO_CLI)?; let o = c.args(a).output().map_err(|e| e.to_string())?; if o.status.success() { Ok(()) } else { Err(format!("You're signed in to the other tenant, but the Azure CLI couldn't go back to the subscription it was on. {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or(""))) } }

/// Trusts what Windows trusts, follows no redirects, and gives up in the end.
pub fn agent() -> Agent { agent_for(90, 120) }
/// The same, for answers that take a while: how many seconds to wait for it to start, and to finish.
pub fn agent_for(start: u64, finish: u64) -> Agent {
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    Agent::config_builder().middleware(crate::demo::web).middleware(crate::logs::web).tls_config(tls).http_status_as_error(false).max_redirects(0).max_redirects_will_error(false).timeout_connect(Some(Duration::from_secs(10))).timeout_recv_response(Some(Duration::from_secs(start))).timeout_recv_body(Some(Duration::from_secs(finish))).user_agent(concat!("RuneCloud/", env!("CARGO_PKG_VERSION"))).build().into()
}
/// Where tokens come from, given what they're for.
pub type Tokens = Box<dyn Fn(&str) -> Result<String, String> + Send + Sync>;
pub struct Az { a: Agent, tokens: Tokens, held: Mutex<HashMap<String, (String, std::time::Instant)>>, pub arm: String, pub graph: String, pub logs: String, /** Tests only: every vault lives here. */ pub vaults: Option<String>, patience: Duration }
impl Az {
    pub fn new() -> Self { Self::with(Box::new(|r| az(&["account", "get-access-token", "--resource", r])?["accessToken"].as_str().map(String::from).ok_or_else(|| "The Azure CLI gave no token.".into()))) }
    /// The same, for one subscription, with whichever sign-in the Azure CLI has for it. That can be in another tenant.
    pub fn at(sub: &str) -> Self { let s = sub.to_string(); Self::with(Box::new(move |r| az(&["account", "get-access-token", "--resource", r, "--subscription", &s])?["accessToken"].as_str().map(String::from).ok_or_else(|| "The Azure CLI gave no token.".into()))) }
    pub fn with(tokens: Tokens) -> Self {
        let a = agent();
        Self { a, tokens, held: Mutex::default(), arm: ARM.into(), graph: GRAPH.into(), logs: LOGS.into(), vaults: None, patience: Duration::from_secs(1) }
    }
    /// Tests only: everything goes to one made-up server.
    pub fn pretend(base: &str) -> Self { let mut z = Self::with(Box::new(|_| Ok("made-up".into()))); z.arm = base.into(); z.graph = format!("{base}/graph"); z.logs = format!("{base}/law"); z.vaults = Some(format!("{base}/vaults")); z.patience = Duration::from_millis(5); z }
    fn token(&self, r: &str) -> Result<String, Trouble> {
        let mut h = self.held.lock().unwrap(); if let Some((t, at)) = h.get(r) && at.elapsed() < Duration::from_secs(240) { return Ok(t.clone()); }
        let t = (self.tokens)(r).map_err(|e| Trouble::new(if e.contains("AADSTS") { How::Denied } else { How::Failed }, format!("No sign-in for this: {e}")))?; h.insert(r.into(), (t.clone(), std::time::Instant::now())); Ok(t)
    }
    fn call(&self, what_for: &str, url: &str, body: Option<&Value>) -> Result<Value, Trouble> {
        let mut last = Trouble::new(How::Failed, "Azure kept saying it was busy."); let tries = if url.contains("/Microsoft.CostManagement/") { 10 } else { 5 };
        for go in 0..tries {
            let auth = format!("Bearer {}", self.token(what_for)?); let r = match body { Some(b) => self.a.post(url).header("Authorization", auth).send_json(b), None => self.a.get(url).header("Authorization", auth).call() };
            let mut r = r.map_err(unreached)?; let code = r.status().as_u16(); let wait = r.headers().iter().filter(|(k, _)| k.as_str().ends_with("retry-after")).filter_map(|(_, h)| h.to_str().ok()?.trim().parse::<u64>().ok()).max(); if code == 204 { return Ok(Value::Null); }
            let v: Result<Value, _> = r.body_mut().with_config().limit(200 << 20).read_json();
            match (code, v) {
                (200..=299, Ok(v)) => return Ok(v), (200..=299, Err(_)) => return Err(Trouble::new(How::Failed, "The answer was cut off or made no sense.")),
                (429 | 500 | 502 | 503 | 504, v) => { last = refused(code, &v.unwrap_or(Value::Null)); if go + 1 < tries { thread::sleep(wait.map_or(self.patience * 2u32.pow(go.min(6)), |w| Duration::from_secs(w.min(60))).min(if self.vaults.is_some() { self.patience } else { Duration::from_secs(60) })); } }
                (_, v) => return Err(refused(code, &v.unwrap_or(Value::Null))),
            }
        }
        Err(last)
    }
    /// A list that can come in pages. Every page has to stay on the server it started from.
    fn list(&self, what_for: &str, base: &str, path: &str, body: Option<&Value>) -> Answer<Value> {
        let (mut all, mut url) = (vec![], format!("{base}{path}"));
        for _ in 0..2000 {
            let v = match self.call(what_for, &url, body) { Ok(v) => v, Err(t) => return Answer::some(all, t) };
            let Some(a) = v["value"].as_array() else { return Answer::some(all, Trouble::new(How::Failed, "The answer had no list in it.")) }; all.extend(a.iter().cloned());
            match v["nextLink"].as_str().or(v["@odata.nextLink"].as_str()).filter(|n| !n.is_empty()) { None => return Answer::got(all), Some(n) if n.starts_with(&format!("{base}/")) => url = n.into(), Some(_) => return Answer::some(all, Trouble::new(How::Failed, "The next page was on another server, so it wasn't followed.")) }
        }
        Answer::some(all, Trouble::new(How::Failed, "There were too many pages."))
    }
    /// Asks Log Analytics. It can take minutes, so this waits as long as Azure does.
    pub fn logs_call(&self, path: &str, q: &str) -> Result<(u16, Value), Trouble> {
        let a = if self.vaults.is_some() { self.a.clone() } else { agent_for(200, 120) }; let mut last = (429, Value::Null); for go in 0..3 { let auth = format!("Bearer {}", self.token(LOGS)?); let mut r = a.post(format!("{}{path}", self.logs)).header("Authorization", auth).header("Prefer", "wait=180").send_json(json!({ "query": q })).map_err(unreached)?; let code = r.status().as_u16(); let v = r.body_mut().with_config().limit(120 << 20).read_json::<Value>().map_err(|_| Trouble::new(How::Failed, "The answer was cut off or made no sense.")); match code { 429 | 502 | 503 if go < 2 => { last = (code, v.unwrap_or(Value::Null)); thread::sleep(self.patience * 4); } 200 => return Ok((200, v?)), c => return Ok((c, v.unwrap_or(Value::Null))) } } Ok(last)
    }
    pub fn arm(&self, path: &str) -> Answer<Value> { self.list(ARM, &self.arm, path, None) }
    /// One thing as it is right now, from the service that looks after it. The search index can be a minute behind.
    pub fn one(&self, id: &str) -> Result<Value, Trouble> {
        let p: Vec<&str> = id.split('/').collect(); let get = |path: String| self.call(ARM, &format!("{}{path}", self.arm), None); if p.len() < 9 { return get(format!("{id}?api-version=2021-04-01")).map_err(gone); } let (ns, kind) = (p[6], p[7..].iter().step_by(2).copied().collect::<Vec<_>>().join("/")); let v = get(format!("/subscriptions/{}/providers/{ns}?api-version=2021-04-01", p[2]))?;
        let of: Vec<&str> = v["resourceTypes"].as_array().into_iter().flatten().find(|t| t["resourceType"].as_str().is_some_and(|t| t.eq_ignore_ascii_case(&kind))).and_then(|t| t["apiVersions"].as_array()).into_iter().flatten().filter_map(Value::as_str).collect(); let Some(ver) = of.iter().find(|v| !v.contains("preview")).or(of.first()) else { return Err(Trouble::new(How::Failed, format!("Azure doesn't say how to read a {kind}."))) };
        let more = if kind.eq_ignore_ascii_case("virtualMachines") { "&$expand=instanceView" } else { "" }; get(format!("{id}?api-version={ver}{more}")).map_err(gone)
    }
    /// Moves things to another group. Asked for once and never again, so nothing is started twice. It can't be cancelled.
    pub fn shift(&self, group: &str, ids: &[String], into: &str) -> Shift {
        let token = || self.token(ARM).map(|t| format!("Bearer {t}")); let auth = match token() { Ok(t) => t, Err(t) => return Shift::Refused(t.why) }; let said = |c: u16, v: &Value| { let w = crate::moves::reasons(v); if w.is_empty() { vec![(format!("Azure answered with error {c}."), String::new())] } else { w } };
        let r = self.a.post(format!("{}{group}/moveResources?api-version=2021-04-01", self.arm)).header("Authorization", auth).send_json(json!({ "resources": ids, "targetResourceGroup": into })); let mut r = match r { Ok(r) => r, Err(e) => return Shift::Unknown(unreached(e).why) }; let code = r.status().as_u16(); let head = |r: &ureq::http::Response<ureq::Body>, k: &str| r.headers().get(k).and_then(|h| h.to_str().ok()).map(String::from); let mut next = head(&r, "location"); let mut wait = head(&r, "retry-after");
        match code { 200 | 204 => return Shift::Done, 202 => {} c if c >= 500 => return Shift::Unknown(format!("Azure answered with error {c}.")), c => { let v: Value = r.body_mut().with_config().limit(20 << 20).read_json().unwrap_or(Value::Null); return Shift::Refused(if c == 401 || c == 403 { refused(c, &v).why } else { said(c, &v).into_iter().map(|w| if w.1.is_empty() { w.0 } else { w.1 }).collect::<Vec<_>>().join(" ") }); } }
        let began = std::time::Instant::now(); let mut lost = String::new(); let Some(mut url) = next.take() else { return Shift::Unknown("Azure didn't say how to follow it.".into()) };
        // Azure gives a move four hours. A bad connection along the way doesn't mean the move is.
        while began.elapsed() < Duration::from_secs(4 * 3600 + 1200) {
            if !url.starts_with(&format!("{}/", self.arm)) { return Shift::Unknown("The answer was on another server, so it wasn't followed.".into()); } thread::sleep(if self.vaults.is_some() { self.patience } else { Duration::from_secs(wait.as_deref().and_then(|w| w.trim().parse::<u64>().ok()).unwrap_or(15).clamp(5, 60)) });
            let auth = match token() { Ok(t) => t, Err(t) => { lost = t.why; if self.vaults.is_some() { break; } continue; } }; let mut r = match self.a.get(&url).header("Authorization", auth).call() { Ok(r) => r, Err(e) => { lost = unreached(e).why; if self.vaults.is_some() { break; } continue; } }; let c = r.status().as_u16();
            match c { 200 | 204 => return Shift::Done, 202 => { if let Some(n) = head(&r, "location") { url = n; } wait = head(&r, "retry-after"); } 401 | 403 | 408 | 429 | 500.. => { lost = format!("Azure answered with error {c}."); if self.vaults.is_some() { break; } } c => { let v: Value = r.body_mut().with_config().limit(20 << 20).read_json().unwrap_or(Value::Null); return Shift::Failed(said(c, &v)); } }
        } Shift::Unknown(if lost.is_empty() { "It was still going after four hours.".into() } else { lost })
    }
    /// Asks whether things could move to another group. Nothing if they could, or every reason they can't. Nothing is moved.
    pub fn would_move(&self, group: &str, ids: &[String], into: &str, stop: &std::sync::atomic::AtomicBool) -> Result<Option<Vec<(String, String)>>, Trouble> {
        let mut url = format!("{}{group}/validateMoveResources?api-version=2021-04-01", self.arm); let mut asked = false; let odd = || Trouble::new(How::Failed, "The answer made no sense, so Azure's word isn't known."); let began = std::time::Instant::now();
        while began.elapsed() < Duration::from_secs(1800) {
            let auth = format!("Bearer {}", self.token(ARM)?); let r = if asked { self.a.get(&url).header("Authorization", auth).call() } else { self.a.post(&url).header("Authorization", auth).send_json(json!({ "resources": ids, "targetResourceGroup": into })) }; let mut r = r.map_err(unreached)?; let code = r.status().as_u16(); let head = |k: &str| r.headers().get(k).and_then(|h| h.to_str().ok()).map(String::from); let wait = head("retry-after").and_then(|w| w.trim().parse::<u64>().ok()).unwrap_or(15).clamp(1, 60); let next = head("location");
            match code {
                204 => return Ok(None),
                202 => { asked = true; if let Some(n) = next { if !n.starts_with(&format!("{}/", self.arm)) { return Err(Trouble::new(How::Failed, "The answer was on another server, so it wasn't followed.")); } url = n; } else if url.contains("/validateMoveResources") { return Err(odd()); } let until = std::time::Instant::now() + if self.vaults.is_some() { self.patience } else { Duration::from_secs(wait) }; while std::time::Instant::now() < until { if stop.load(std::sync::atomic::Ordering::Relaxed) { return Err(Trouble::new(How::Failed, "Stopped. Azure may still be checking, which does no harm.")); } thread::sleep(Duration::from_millis(200).min(until - std::time::Instant::now().min(until))); } }
                c => { let v: Value = r.body_mut().with_config().limit(20 << 20).read_json().unwrap_or(Value::Null); if c == 401 || c == 403 || c == 429 || c >= 500 || c == 404 && !asked { return Err(refused(c, &v)); } let why = crate::moves::reasons(&v); return if c >= 400 && !why.is_empty() { Ok(Some(why)) } else { Err(odd()) }; }
            }
        } Err(Trouble::new(How::Failed, "Azure was still checking after half an hour."))
    }
    /// The rules a network manager puts on a network, from every manager there is, seen or not. It hands over 20 at a time.
    pub fn admin_rules(&self, net: &str) -> Answer<Value> {
        let url = format!("{}{net}/listNetworkManagerEffectiveSecurityAdminRules?api-version=2024-05-01", self.arm); let (mut all, mut ask) = (vec![], json!({})); for _ in 0..500 { let v = match self.call(ARM, &url, Some(&ask)) { Ok(v) => v, Err(t) => return Answer::some(all, t) }; let Some(a) = v["value"].as_array() else { return Answer::some(all, Trouble::new(How::Failed, "The answer had no list in it.")) }; all.extend(a.iter().cloned()); match v["skipToken"].as_str().filter(|s| !s.is_empty()) { None => return Answer::got(all), Some(s) if ask["skipToken"] != s => ask = json!({ "skipToken": s }), Some(_) => return Answer::some(all, Trouble::new(How::Failed, "It kept giving the same page.")) } } Answer::some(all, Trouble::new(How::Failed, "There were too many pages."))
    }
    /// What's been changed in a Cloud NGFW's rulestack and not deployed. It only reads, though Azure has it asked for with a POST.
    pub fn pending(&self, stack: &str) -> Result<Value, Trouble> { let v = self.call(ARM, &format!("{}{stack}/getChangeLog?api-version=2025-10-08", self.arm), Some(&json!({})))?; if v["changes"].is_array() || v.as_object().is_some_and(|o| !o.contains_key("error")) { Ok(v) } else { Err(Trouble::new(How::Failed, "The answer made no sense.")) } }
    /// Asks Network Watcher about a machine: which rule it would use, or which way something would go. It sends no traffic and changes nothing.
    pub fn watcher(&self, watcher: &str, what: &str, ask: &Value) -> Result<Value, Trouble> {
        let mut url = format!("{}{watcher}/{what}?api-version=2024-05-01", self.arm); let mut asked = false; let began = std::time::Instant::now(); while began.elapsed() < Duration::from_secs(180) {
            let auth = format!("Bearer {}", self.token(ARM)?); let r = if asked { self.a.get(&url).header("Authorization", auth).call() } else { self.a.post(&url).header("Authorization", auth).send_json(ask) }; let mut r = r.map_err(unreached)?; let code = r.status().as_u16(); let head = |k: &str| r.headers().get(k).and_then(|h| h.to_str().ok()).map(String::from); let next = head("location"); let wait = head("retry-after").and_then(|w| w.trim().parse::<u64>().ok()).unwrap_or(3).clamp(1, 20); let v: Value = r.body_mut().with_config().limit(5 << 20).read_json().unwrap_or(Value::Null);
            match code { 200 if v.is_object() => return Ok(v), 202 => { asked = true; match next { Some(n) if n.starts_with(&format!("{}/", self.arm)) => url = n, Some(_) => return Err(Trouble::new(How::Failed, "The answer was on another server, so it wasn't followed.")), None if url.contains(what) => return Err(Trouble::new(How::Failed, "Azure didn't say where its answer would be.")), None => {} } thread::sleep(if self.vaults.is_some() { self.patience } else { Duration::from_secs(wait) }); } 200..=299 => return Err(Trouble::new(How::Failed, "The answer made no sense.")), c => return Err(refused(c, &v)) }
        } Err(Trouble::new(How::Failed, "Azure took more than three minutes, so RuneCloud stopped waiting."))
    }
    pub fn arm_ask(&self, path: &str) -> Answer<Value> { self.list(ARM, &self.arm, path, Some(&json!({}))) }
    /// What a subscription has cost. The answer is a table, and one in many parts has to stay with Azure.
    pub fn cost(&self, sub: &str, ask: &Value) -> crate::costs::Rows {
        let (mut all, mut url) = (vec![], format!("{}/subscriptions/{sub}/providers/Microsoft.CostManagement/query?api-version=2025-03-01", self.arm)); let odd = || Trouble::new(How::Failed, "The answer had no table in it.");
        for _ in 0..500 {
            let v = match self.call(ARM, &url, Some(ask)) { Ok(v) => v, Err(t) => return Answer::some(all, t) }; if v.is_null() { return Answer::got(all); } let Some(r) = crate::costs::table(&v) else { return Answer::some(all, odd()) }; all.extend(r);
            match v["properties"]["nextLink"].as_str().filter(|n| !n.is_empty()) { None => return Answer::got(all), Some(n) if n.starts_with(&format!("{}/", self.arm)) => url = n.into(), Some(_) => return Answer::some(all, Trouble::new(How::Failed, "The next page was on another server, so it wasn't followed.")) }
        }
        Answer::some(all, Trouble::new(How::Failed, "There were too many pages."))
    }
    /// Whether this could be a storage account's name. The sign-in goes to nothing else.
    pub fn account(s: &str) -> bool { (3..=24).contains(&s.len()) && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) }
    /// The text of one blob.
    pub fn blob(&self, account: &str, path: &str) -> Result<String, Trouble> {
        if !Self::account(account) { return Err(Trouble::new(How::Failed, "That isn't a storage account.")); } let base = match &self.vaults { Some(b) => format!("{}/blobs/{account}", b.trim_end_matches("/vaults")), None => format!("https://{account}.blob.core.windows.net") }; let mut last = Trouble::new(How::Failed, "Azure kept saying it was busy.");
        for go in 0..4u32 {
            let mut r = self.a.get(format!("{base}{path}")).header("Authorization", format!("Bearer {}", self.token(STORAGE)?)).header("x-ms-version", "2023-11-03").call().map_err(unreached)?; let code = r.status().as_u16(); let t = r.body_mut().with_config().limit(200 << 20).read_to_string().map_err(|_| Trouble::new(How::Failed, "The answer was cut off or made no sense."))?; if code == 200 { return Ok(t); } let c = between(&t, "Code").into_iter().next().unwrap_or_default();
            match (code, c.as_str()) { (429 | 500..=599, _) => { last = Trouble::new(How::Failed, format!("Azure answered with error {code}.")); thread::sleep(self.patience * 2u32.pow(go)); } (_, "AuthorizationFailure" | "PublicAccessNotPermitted" | "NetworkSecurityPerimeterDenied") => return Err(Trouble::new(How::Blocked, format!("It only answers on networks it knows, and this isn't one. ({c})"))), (401 | 403, _) => return Err(Trouble::new(How::Denied, format!("You don't have permission to read what's in it. ({})", if c.is_empty() { code.to_string() } else { c }))), (404, _) => return Err(Trouble::new(How::Missing, "It isn't there.")), _ => return Err(Trouble::new(How::Failed, format!("Azure answered with error {code}. ({c})"))) }
        } Err(last)
    }
    /// A role that was given, by its ID. None only when Azure says that it isn't there, and not when it can't be seen.
    pub fn role_given(&self, id: &str) -> Result<Option<Value>, Trouble> { let (c, v) = self.role_do("GET", id, None)?; match (c, v["error"]["code"].as_str()) { (200, _) if v["properties"]["principalId"].is_string() => Ok(Some(v)), (404, Some("RoleAssignmentNotFound")) => Ok(None), (200, _) => Err(Trouble::new(How::Failed, "The answer made no sense.")), (c, _) => Err(refused(c, &v)) } }
    /// Takes a role away. Asked for once. One that isn't there is fine.
    pub fn role_take(&self, id: &str) -> Result<(), Trouble> { let (c, v) = self.role_do("DELETE", id, None)?; if c == 200 || c == 204 { Ok(()) } else { Err(refused(c, &v)) } }
    /// Gives a role back as it was, under the same ID.
    pub fn role_give(&self, id: &str, was: &Value) -> Result<(), Trouble> { let mut p = was.clone(); if let Some(o) = p.as_object_mut() { o.remove("scope"); } let (c, v) = self.role_do("PUT", id, Some(&json!({ "properties": p })))?; if c == 200 || c == 201 { Ok(()) } else { Err(refused(c, &v)) } }
    fn role_do(&self, how: &str, id: &str, body: Option<&Value>) -> Result<(u16, Value), Trouble> {
        let l = id.to_lowercase(); let good = l.starts_with('/') && !l.contains("..") && !l.contains(['?', '#', '%']) && l.rsplit_once("/providers/microsoft.authorization/roleassignments/").is_some_and(|(_, g)| g.len() == 36 && g.chars().all(|c| c.is_ascii_hexdigit() || c == '-')); if !good { return Err(Trouble::new(How::Failed, "That isn't the ID of a role someone was given.")); }
        let url = format!("{}{id}?api-version=2022-04-01", self.arm); let tries = if how == "GET" { 4 } else { 1 }; let mut last = Trouble::new(How::Failed, "Azure kept saying it was busy."); for go in 0..tries { let auth = format!("Bearer {}", self.token(ARM)?); let r = match how { "GET" => self.a.get(&url).header("Authorization", auth).call(), "DELETE" => self.a.delete(&url).header("Authorization", auth).call(), _ => self.a.put(&url).header("Authorization", auth).send_json(body.unwrap_or(&Value::Null)) }; let mut r = r.map_err(unreached)?; let c = r.status().as_u16(); let v: Value = r.body_mut().with_config().limit(4 << 20).read_json().unwrap_or(Value::Null); if how == "GET" && (c == 429 || c >= 500) { last = refused(c, &v); if go + 1 < tries { self.pause(); } continue; } return Ok((c, v)); } Err(last)
    }
    /// Something in the migration service. None only when Azure says that it isn't there.
    pub fn haul_get(&self, id: &str, ver: &str) -> Result<Option<Value>, Trouble> {
        let url = format!("{}{id}?api-version={ver}", self.arm); let mut last = Trouble::new(How::Failed, "Azure kept saying it was busy."); for go in 0..4 {
            let auth = format!("Bearer {}", self.token(ARM)?); let mut r = self.a.get(&url).header("Authorization", auth).call().map_err(unreached)?; let c = r.status().as_u16(); let v: Result<Value, _> = r.body_mut().with_config().limit(20 << 20).read_json();
            match (c, v) { (200, Ok(v)) if v["properties"].is_object() => return Ok(Some(v)), (200, _) => return Err(Trouble::new(How::Failed, "The answer made no sense.")), (404, _) => return Ok(None), (c, v) if c == 429 || c >= 500 => { last = refused(c, &v.unwrap_or(Value::Null)); if go < 3 { self.pause(); } } (c, v) => return Err(refused(c, &v.unwrap_or(Value::Null))) }
        } Err(last)
    }
    /// Makes one thing that getting ready to migrate needs. Only these kinds, asked for once, and never over something that's there.
    pub fn prep_put(&self, id: &str, ver: &str, body: &Value) -> Result<(), (bool, String)> {
        let l = id.to_lowercase(); let kind = l.rsplit_once("/providers/").map(|x| x.1.split('/').enumerate().filter(|(n, _)| *n == 0 || n % 2 == 1).map(|x| x.1).collect::<Vec<_>>().join("/")).unwrap_or_default(); let good = l.starts_with("/subscriptions/") && !l.contains("..") && !l.contains(['?', '#', '%']) && ["microsoft.migrate/migrateprojects", "microsoft.migrate/migrateprojects/solutions", "microsoft.storage/storageaccounts", "microsoft.authorization/roleassignments", "microsoft.authorization/locks", "microsoft.recoveryservices/vaults/replicationpolicies", "microsoft.recoveryservices/vaults/replicationfabrics/replicationprotectioncontainers/replicationprotectioncontainermappings"].contains(&kind.as_str()); if !good { return Err((false, "That isn't something this step makes.".into())); }
        let auth = format!("Bearer {}", self.token(ARM).map_err(|t| (false, t.why))?); let mut r = self.a.put(format!("{}{id}?api-version={ver}", self.arm)).header("Authorization", auth).send_json(body).map_err(|e| (true, unreached(e).why))?; let c = r.status().as_u16(); if (200..300).contains(&c) { return Ok(()); } let v: Value = r.body_mut().with_config().limit(4 << 20).read_json().unwrap_or(Value::Null); if c == 409 && v["error"]["code"] == "RoleAssignmentExists" { return Ok(()); } Err((c >= 500, refused(c, &v).why))
    }
    /// Makes, changes or deletes one thing that a move to another tenant needs. Only these kinds, and asked for once. Gives where to ask how it's doing, or `key ` and an opened disk's address when that comes straight away.
    pub fn cross(&self, how: &str, id: &str, what: &str, ver: &str, body: Option<&Value>) -> Result<Option<String>, (bool, String)> {
        let l = id.to_lowercase(); let p: Vec<&str> = l.split('/').collect(); let kind = if p.len() == 9 && p[1] == "subscriptions" && p[3] == "resourcegroups" && p[5] == "providers" && p.iter().skip(1).all(|x| !x.is_empty()) { format!("{}/{}", p[6], p[7]) } else { String::new() }; let clean = !l.contains("..") && !l.contains(['?', '#', '%', ' ']); let good = clean && match kind.as_str() { "microsoft.compute/disks" | "microsoft.compute/snapshots" => matches!((how, what), ("PUT" | "DELETE", "") | ("POST", "/beginGetAccess" | "/endGetAccess")), "microsoft.network/networkinterfaces" => matches!((how, what), ("PUT" | "DELETE", "")), "microsoft.compute/virtualmachines" => matches!((how, what), ("PUT" | "DELETE", "") | ("POST", "/deallocate" | "/start")), _ => false }; if !good { return Err((false, "That isn't something this step does.".into())); }
        let auth = format!("Bearer {}", self.token(ARM).map_err(|t| (false, t.why))?); let url = format!("{}{id}{what}?api-version={ver}", self.arm); let none = json!({}); let b = body.unwrap_or(&none); let r = match how { "PUT" => self.a.put(&url).header("Authorization", auth).send_json(b), "DELETE" => self.a.delete(&url).header("Authorization", auth).call(), _ => self.a.post(&url).header("Authorization", auth).send_json(b) }; let mut r = r.map_err(|e| (true, unreached(e).why))?; let c = r.status().as_u16();
        let go = ["azure-asyncoperation", "location"].iter().find_map(|k| r.headers().get(*k)?.to_str().ok()).filter(|h| h.starts_with(&format!("{}/", self.arm))).map(String::from); let v: Value = r.body_mut().with_config().limit(8 << 20).read_json().unwrap_or(Value::Null); if !(200..300).contains(&c) { return Err((c >= 500, refused(c, &v).why)); } if what == "/beginGetAccess" && c == 200 && let Some(s) = secret(&v) { return Ok(Some(format!("key {s}"))); } Ok(go)
    }
    /// Asks how something that was started is doing. None while it's still going.
    pub fn crossed(&self, go: &str) -> Result<Option<Result<Value, String>>, Trouble> {
        if !go.starts_with(&format!("{}/", self.arm)) { return Err(Trouble::new(How::Failed, "Azure's answer led somewhere else.")); } let mut r = self.a.get(go).header("Authorization", format!("Bearer {}", self.token(ARM)?)).call().map_err(unreached)?; let c = r.status().as_u16(); let v: Value = r.body_mut().with_config().limit(8 << 20).read_json().unwrap_or(Value::Null); if c == 202 { return Ok(None); } if c == 429 || c >= 500 { return Err(refused(c, &v)); }
        if let Some(s) = v["status"].as_str() { return Ok(match s.to_lowercase().as_str() { "succeeded" => Some(Ok(v)), "failed" | "canceled" => Some(Err(v["error"]["message"].as_str().unwrap_or("Azure didn't say why.").chars().take(500).collect())), _ => None }); } Ok(Some(if (200..300).contains(&c) { Ok(v) } else { Err(refused(c, &v).why) }))
    }
    /// Asks the migration service to do something to one machine. Asked for once and never again, so nothing is started twice.
    /// Gives the job to follow, if Azure named one. An error says whether it may have begun anyway.
    pub fn haul_send(&self, how: &str, id: &str, what: &str, body: Option<&Value>) -> Result<String, (bool, String)> {
        let l = id.to_lowercase(); let good = l.starts_with("/subscriptions/") && !l.contains("..") && !l.contains(['?', '#', '%']) && l.split_once("/replicationmigrationitems/").is_some_and(|(_, n)| !n.is_empty() && !n.contains('/')) && ["", "/testMigrate", "/testMigrateCleanup", "/migrate", "/pauseReplication", "/resumeReplication", "/resync"].contains(&what); if !good { return Err((false, "That isn't something the migration service looks after.".into())); }
        let auth = format!("Bearer {}", self.token(ARM).map_err(|t| (false, t.why))?); let url = format!("{}{id}{what}?api-version={}", self.arm, crate::haul::VER); let none = json!({}); let b = body.unwrap_or(&none); let r = match how { "PUT" => self.a.put(&url).header("Authorization", auth).send_json(b), "DELETE" => self.a.delete(&url).header("Authorization", auth).call(), _ => self.a.post(&url).header("Authorization", auth).send_json(b) };
        let mut r = r.map_err(|e| (true, unreached(e).why))?; let c = r.status().as_u16(); let job = ["location", "azure-asyncoperation"].iter().filter_map(|k| r.headers().get(*k)?.to_str().ok()).find_map(|h| { let mut w = h.split(['/', '?']); w.find(|w| w.eq_ignore_ascii_case("replicationJobs"))?; w.next().map(String::from) }).unwrap_or_default();
        if (200..300).contains(&c) { return Ok(job); } let v: Value = r.body_mut().with_config().limit(4 << 20).read_json().unwrap_or(Value::Null); let t = refused(c, &v); Err((c >= 500, t.why))
    }
    /// A moment for Azure to catch up with itself.
    pub fn pause(&self) { thread::sleep(if self.vaults.is_some() { self.patience } else { Duration::from_secs(3) }); }
    /// When someone last changed something in a subscription, between two times. Azure keeps 90 days.
    pub fn acted(&self, sub: &str, who: &str, from: i64, to: i64) -> Result<Option<i64>, Trouble> {
        let at = |n: i64| jiff::Timestamp::from_second(n).map_or(String::new(), |t| t.to_string()); let who = who.replace('\'', "''"); let mut url = format!("{}/subscriptions/{sub}/providers/Microsoft.Insights/eventtypes/management/values?api-version=2015-04-01&$filter={}&$select=eventTimestamp", self.arm, crate::repos::coded(&format!("eventTimestamp ge '{}' and eventTimestamp le '{}' and caller eq '{who}'", at(from), at(to))));
        // The newest come first, but a page can be empty with more to follow.
        for _ in 0..20 { let v = self.call(ARM, &url, None)?; let Some(a) = v["value"].as_array() else { return Err(Trouble::new(How::Failed, "The answer had no list in it.")) }; if let Some(n) = a.iter().filter_map(|e| e["eventTimestamp"].as_str()?.parse::<jiff::Timestamp>().ok()).map(|t| t.as_second()).max() { return Ok(Some(n)); } match v["nextLink"].as_str().filter(|n| !n.is_empty()) { None => return Ok(None), Some(n) if n.starts_with(&format!("{}/", self.arm)) => url = n.into(), Some(_) => return Err(Trouble::new(How::Failed, "The next page was on another server, so it wasn't followed.")) } } Err(Trouble::new(How::Failed, "There were too many pages."))
    }
    /// The names of what's in a storage account, or in a container.
    pub fn blobs(&self, account: &str, path: &str, tag: &str) -> Answer<String> {
        let mut all = vec![]; let mut mark = String::new(); for _ in 0..200 { let t = match self.blob(account, &format!("{path}{mark}")) { Ok(t) => t, Err(e) => return Answer::some(all, e) }; if !t.contains("<EnumerationResults") { return Answer::some(all, Trouble::new(How::Failed, "The answer had no list in it.")); } all.extend(between(&t, tag).iter().filter_map(|x| between(x, "Name").into_iter().next())); match between(&t, "NextMarker").into_iter().next().filter(|m| !m.is_empty()) { None => return Answer::got(all), Some(m) => mark = format!("&marker={}", crate::repos::coded(&m)) } } Answer::some(all, Trouble::new(How::Failed, "There were too many pages."))
    }
    /// One thing from Azure or Entra, by its whole address.
    pub fn one_of(&self, path: &str) -> Answer<Value> { match self.call(ARM, &format!("{}{path}", self.arm), None) { Ok(v) if v.is_object() => Answer::got(vec![v]), Ok(_) => Answer::no(Trouble::new(How::Failed, "The answer made no sense.")), Err(t) => Answer::no(t) } }
    pub fn graph_one(&self, path: &str) -> Answer<Value> { match self.call(GRAPH, &format!("{}{path}", self.graph), None) { Ok(v) if v.is_object() => Answer::got(vec![v]), Ok(_) => Answer::no(Trouble::new(How::Failed, "The answer made no sense.")), Err(t) => Answer::no(t) } }
    pub fn graph(&self, path: &str) -> Answer<Value> { self.list(GRAPH, &self.graph, path, None) }
    /// Names and dates in a vault. The values are never asked for.
    pub fn vault(&self, uri: &str, kind: &str) -> Answer<Value> {
        let host = uri.trim_start_matches("https://").trim_end_matches('/').to_lowercase(); let good = host.strip_suffix(".vault.azure.net").is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        if !good || !uri.starts_with("https://") { return Answer::no(Trouble::new(How::Failed, format!("Its address, {uri}, isn't one RuneCloud will send a sign-in to."))); }
        let base = match &self.vaults { Some(b) => format!("{b}/{}", host.split('.').next().unwrap()), None => format!("https://{host}") }; self.list(VAULT, &base, &format!("/{kind}?api-version=7.4&maxresults=25"), None)
    }
    /// What Azure's public status page says to everyone. No sign-in goes with it.
    pub fn status(&self) -> Answer<crate::watch::Notice> {
        let url = if self.vaults.is_some() { format!("{}/status/feed/", self.arm) } else { "https://azure.status.microsoft/en-us/status/feed/".into() };
        match self.a.get(&url).call() { Err(e) => Answer::no(unreached(e)), Ok(r) if r.status().as_u16() != 200 => Answer::no(Trouble::new(How::Failed, format!("It answered with error {}.", r.status().as_u16()))), Ok(mut r) => match r.body_mut().with_config().limit(8 << 20).read_to_string().ok().and_then(|s| crate::watch::feed(&s)) { Some(v) => Answer::got(v), None => Answer::no(Trouble::new(How::Failed, "The answer was cut off or made no sense.")) } }
    }
    /// Azure Resource Graph: one question across everything this person can read. It leaves out what they can't,
    /// without a word, which is why the inventory looks for gaps in other ways too.
    pub fn search(&self, query: &str) -> Answer<Value> { self.searched(query, false) }
    /// The same, with what's inherited from management groups and from the very top.
    pub fn search_above(&self, query: &str) -> Answer<Value> { self.searched(query, true) }
    fn searched(&self, query: &str, above: bool) -> Answer<Value> {
        let (mut all, mut skip): (Vec<Value>, Option<String>) = (vec![], None); let url = format!("{}/providers/Microsoft.ResourceGraph/resources?api-version=2022-10-01", self.arm);
        for _ in 0..2000 {
            let mut o = json!({ "resultFormat": "objectArray", "$top": 1000 }); if above { o["authorizationScopeFilter"] = json!("AtScopeAboveAndBelow"); } if let Some(s) = &skip { o["$skipToken"] = json!(s); }
            let v = match self.call(ARM, &url, Some(&json!({ "query": query, "options": o }))) { Ok(v) => v, Err(t) => return Answer::some(all, t) };
            let Some(a) = v["data"].as_array() else { return Answer::some(all, Trouble::new(How::Failed, "The answer had no list in it.")) }; all.extend(a.iter().cloned()); let total = v["totalRecords"].as_u64().unwrap_or(0) as usize;
            match v["$skipToken"].as_str().filter(|s| !s.is_empty()) {
                Some(s) => skip = Some(s.into()),
                None if all.len() < total || v["resultTruncated"] == "true" => return Answer::some(all, Trouble::new(How::Failed, format!("Azure said there are {total} and stopped."))),
                None => return Answer::got(all),
            }
        }
        Answer::some(all, Trouble::new(How::Failed, "There were too many pages."))
    }
}
impl Default for Az { fn default() -> Self { Self::new() } }

/// How a move went.
#[derive(Debug, Clone, PartialEq)] pub enum Shift { Done, /** It never began. */ Refused(String), /** It began, and Azure gave up on it. Some of it may have moved. */ Failed(Vec<(String, String)>), /** RuneCloud lost sight of it. */ Unknown(String) }
fn gone(t: Trouble) -> Trouble { if t.why.contains("NotFound") || t.why.contains("not found") || t.why.contains("not be found") || t.why.contains("404") { Trouble::new(t.how, "It isn't there any more.") } else { t } }
pub fn unreached(e: ureq::Error) -> Trouble {
    use std::io::ErrorKind::*;
    match e {
        ureq::Error::HostNotFound => Trouble::new(How::Blocked, "Its name doesn't lead anywhere from this PC. It may only exist on a private network."), ureq::Error::Timeout(_) => Trouble::new(How::Blocked, "It didn't answer in time. It may only answer on another network."),
        ureq::Error::Io(e) if matches!(e.kind(), ConnectionRefused | ConnectionReset | ConnectionAborted | TimedOut | HostUnreachable | NetworkUnreachable | WouldBlock) => Trouble::new(How::Blocked, "The connection was refused or dropped. It may only answer on another network."), e => Trouble::new(How::Failed, format!("It couldn't be reached: {e}")),
    }
}
/// What's between <tag> and </tag>, each time. Storage still answers in XML.
/// The address that lets someone read or write a disk, wherever Azure puts it in its answer.
pub fn secret(v: &Value) -> Option<String> { [&v["accessSAS"], &v["properties"]["output"]["accessSAS"], &v["properties"]["accessSAS"], &v["output"]["accessSAS"]].into_iter().find_map(|s| s.as_str().map(String::from)) }
pub(crate) fn between(s: &str, tag: &str) -> Vec<String> { let (a, b) = (format!("<{tag}>"), format!("</{tag}>")); s.split(&a).skip(1).filter_map(|x| Some(x.split_once(&b)?.0.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&apos;", "'").replace("&amp;", "&"))).collect() }
/// Azure's reasons, in plain words, with its own kept at the end.
fn refused(code: u16, v: &Value) -> Trouble {
    let e = &v["error"]; let c = e["innererror"]["code"].as_str().or(e["code"].as_str()).unwrap_or(""); let said: String = e["message"].as_str().unwrap_or("").lines().next().unwrap_or("").chars().take(300).collect(); let tail = match (c.is_empty(), said.is_empty()) { (true, true) => format!(" (error {code})"), (false, true) => format!(" ({c})"), (_, false) => format!(" Azure's words: {said}") };
    match (code, c) {
        (_, "ForbiddenByFirewall" | "ForbiddenByConnection") => Trouble::new(How::Blocked, format!("It only answers on networks it knows, and this isn't one.{tail}")),
        (403, _) if said.contains("Client address") || said.contains("private link") || said.contains("Public network access") => Trouble::new(How::Blocked, format!("It only answers on networks it knows, and this isn't one.{tail}")),
        (_, "AccountCostDisabled" | "DepartmentCostDisabled" | "IndirectCostDisabled" | "BillingAccessDenied") => Trouble::new(How::Denied, format!("Your billing settings hide charges from people who only have Azure roles. A billing administrator or your Azure partner can change that.{tail}")),
        (_, "DisallowedOperation" | "SubscriptionTypeNotSupported") => Trouble::new(How::Failed, format!("Azure doesn't show costs for this kind of subscription.{tail}")),
        (401, _) => Trouble::new(How::Denied, format!("It doesn't accept this sign-in. It may belong to another tenant.{tail}")), (403, _) => Trouble::new(How::Denied, format!("You don't have permission.{tail}")),
        (429, _) => Trouble::new(How::Failed, "Azure kept saying it was busy. Refresh again in a few minutes."), (300..=399, _) => Trouble::new(How::Failed, "It pointed somewhere else, so RuneCloud didn't follow."), _ => Trouble::new(How::Failed, format!("Azure answered with an error.{tail}")),
    }
}
#[cfg(test)] mod tests { use super::*; #[test] fn other_clouds_are_said() { assert_eq!(reads(&json!({"environmentName":"AzureCloud","user":{"name":"a@b.c"},"tenantId":"t"})).unwrap().name, "a@b.c"); assert!(reads(&json!({"environmentName":"AzureUSGovernment"})).unwrap_err().contains("AzureUSGovernment")); } }
