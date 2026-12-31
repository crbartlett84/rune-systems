//! Where the Terraform lives: GitHub, GitHub Enterprise and Azure DevOps. Everything here only reads, except the few calls that take a `Leave`.
//!
//! Sign-ins belong to the GitHub CLI and the Azure CLI. RuneCloud asks them for a token each time and keeps none.
use crate::{answer::{Answer, How, Trouble}, azure, tools::{self, Kind}};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{sync::Mutex, thread};

pub const DEVOPS: &str = "dev.azure.com"; const DEVOPS_ID: &str = "499b84ac-1321-427f-aa17-267ca6975798";
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)] pub struct Repo { pub host: String, pub owner: String, /** Azure DevOps only. */ pub project: String, pub name: String }
fn clean(s: &str) -> bool { !s.is_empty() && s != "." && s != ".." && s.chars().all(|c| c.is_alphanumeric() || "-_. ".contains(c)) }
impl Repo {
    /// Takes what's in the browser's address bar, or a clone address.
    pub fn parse(s: &str) -> Result<Self, String> {
        let bad = || "That isn't a repo RuneCloud knows. Paste its address from the browser, like https://github.com/contoso/platform.".to_string(); let s = s.trim(); let s = s.strip_prefix("https://").or(s.strip_prefix("git@")).unwrap_or(s); if s.contains("://") { return Err(bad()); } let s = s.split(['?', '#']).next().unwrap_or("").trim_end_matches('/'); let s = s.rsplit_once('@').map_or(s, |x| x.1);
        let (host, rest) = s.split_once(['/', ':']).ok_or_else(bad)?; let host = host.to_lowercase(); let p: Vec<String> = rest.split('/').map(plain).collect(); if !host.contains('.') || !host.chars().all(|c| c.is_ascii_alphanumeric() || "-.".contains(c)) { return Err(bad()); }
        let r = if host == DEVOPS || host.ends_with(".visualstudio.com") { let mut p = p; if host != DEVOPS { p.insert(0, host.split('.').next().unwrap_or("").into()); if p.get(1).is_some_and(|x| x == "DefaultCollection") { p.remove(1); } } match p.as_slice() { [o, g, r, ..] if g == "_git" => Self { host: DEVOPS.into(), owner: o.clone(), project: r.clone(), name: r.clone() }, [o, j, g, r, ..] if g == "_git" => Self { host: DEVOPS.into(), owner: o.clone(), project: j.clone(), name: r.clone() }, _ => return Err(bad()) } }
            else { match p.as_slice() { [o, r, ..] => Self { host, owner: o.clone(), project: String::new(), name: r.trim_end_matches(".git").into() }, _ => return Err(bad()) } }; if clean(&r.owner) && clean(&r.name) && (r.project.is_empty() || clean(&r.project)) { Ok(r) } else { Err(bad()) }
    }
    pub fn devops(&self) -> bool { self.host == DEVOPS }
    pub fn full(&self) -> String { if self.devops() && self.project != self.name { format!("{}/{}/{}", self.owner, self.project, self.name) } else { format!("{}/{}", self.owner, self.name) } }
    pub fn url(&self) -> String { if self.devops() { format!("https://{DEVOPS}/{}/{}/_git/{}", coded(&self.owner), coded(&self.project), coded(&self.name)) } else { format!("https://{}/{}/{}", self.host, self.owner, self.name) } }
    pub fn line(&self, branch: &str, file: &str, n: usize) -> String { if self.devops() { format!("{}?path=/{}&version=GB{}&line={n}&lineEnd={}&lineStartColumn=1&lineEndColumn=1", self.url(), coded(file), coded(branch), n + 1) } else { format!("{}/blob/{}/{}#L{n}", self.url(), coded(branch).replace("%2F", "/"), coded(file).replace("%2F", "/")) } }
}
fn plain(s: &str) -> String { let b = s.as_bytes(); let mut o = vec![]; let mut i = 0; while i < b.len() { if b[i] == b'%' && let Some(x) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) { o.push(x); i += 3; } else { o.push(b[i]); i += 1; } } String::from_utf8_lossy(&o).into() }
pub fn coded(s: &str) -> String { s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect() }

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)] pub enum State { Good, Bad, Going, /** Waiting for someone to say yes. */ Waiting, #[default] Stopped }
impl State { pub fn word(self) -> &'static str { match self { State::Good => "Passed", State::Bad => "Failed", State::Going => "Running", State::Waiting => "Waiting", State::Stopped => "Stopped" } } }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Run { pub name: String, pub branch: String, pub sha: String, /** The pull request it was for. */ pub pull: u64, pub state: State, pub at: i64, pub by: String, pub url: String }
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Pull { pub n: u64, pub title: String, pub by: String, pub at: i64, pub draft: bool, pub sha: String, pub url: String, pub check: Option<State> }
fn t(v: &Value) -> String { v.as_str().unwrap_or("").to_string() }
fn when(v: &Value) -> i64 { v.as_str().and_then(|s| s.parse::<jiff::Timestamp>().ok()).map_or(0, |t| t.as_second()) }

/// Permission to write to a repo or a task. There's no way to make one except from the person's own switch.
pub struct Leave(());
impl Leave { pub fn given(switch: bool) -> Option<Self> { switch.then_some(Self(())) } }
type Tokens = Box<dyn Fn(&Repo) -> Result<String, String> + Send + Sync>;
pub struct Git { a: ureq::Agent, tokens: Tokens, held: Mutex<Vec<(String, String)>>, fake: Option<String> }
/// What a write to this address does, for the audit log.
fn made(path: &str) -> &'static str { let p = crate::logs::address(path); let p = p.trim_end_matches('/'); if p.ends_with("/comments") { "Comment on a task" } else if p.ends_with("/pulls") || p.ends_with("/pullrequests") { "Open a draft pull request" } else if p.ends_with("/trees") || p.ends_with("/commits") { "Prepare a commit" } else if p.ends_with("/refs") || p.ends_with("/pushes") { "Make a branch" } else { "Write" } }
impl Default for Git { fn default() -> Self { Self { a: azure::agent(), tokens: Box::new(|r| if r.devops() { azure::token_for(DEVOPS_ID) } else { gh_token(&r.host) }), held: Mutex::default(), fake: None } } }
/// What the GitHub CLI holds for this address, and nothing for one it doesn't know.
fn gh_token(host: &str) -> Result<String, String> { let mut c = tools::command(Kind::GitHub).ok_or("The GitHub CLI isn't on this PC. Setup can install it.")?; let o = c.args(["auth", "token", "--hostname", host]).output().map_err(|e| e.to_string())?; let s = String::from_utf8_lossy(&o.stdout).trim().to_string(); if o.status.success() && !s.is_empty() { Ok(s) } else { Err(format!("You aren't signed in to {host}. Setup can do that.")) } }
impl Git {
    /// Tests only: everything goes to one made-up server.
    pub fn pretend(base: &str) -> Self { Self { tokens: Box::new(|_| Ok("made-up".into())), fake: Some(base.into()), ..Self::default() } }
    fn base(&self, r: &Repo) -> String {
        match (&self.fake, r.devops()) { (Some(b), true) => format!("{b}/ado/{}/{}", coded(&r.owner), coded(&r.project)), (Some(b), _) => format!("{b}/gh/repos/{}/{}", r.owner, r.name), (_, true) => format!("https://{DEVOPS}/{}/{}", coded(&r.owner), coded(&r.project)), _ => { let h = match r.host.as_str() { "github.com" => "https://api.github.com".into(), h if h.ends_with(".ghe.com") => format!("https://api.{h}"), h => format!("https://{h}/api/v3") }; format!("{h}/repos/{}/{}", r.owner, r.name) } }
    }
    fn get(&self, r: &Repo, path: &str, accept: &str) -> Result<String, Trouble> { self.call(r, &format!("{}{path}", self.base(r)), accept, None) }
    /// A question that's too long for an address. It changes nothing.
    pub fn ask(&self, r: &Repo, path: &str, body: &Value) -> Result<Value, Trouble> { self.call(r, &format!("{}{path}", self.base(r)), "application/json", Some((body, 3))).and_then(sense) }
    /// Sent once, so nothing is ever made twice.
    fn write(&self, _: &Leave, r: &Repo, path: &str, body: &Value) -> Result<Value, String> { let to = format!("{}/{}/{} {}", r.host, r.owner, r.name, crate::logs::address(path)); let what = crate::repos::made(path); crate::logs::audit(what, &to, "About to send").map_err(|e| format!("{e} RuneCloud doesn't change anything it can't write down, so nothing was sent."))?; let o = self.call(r, &format!("{}{path}", self.base(r)), "application/json", Some((body, 1))).and_then(sense).map_err(|e| e.why); crate::logs::noted(what, &to, match &o { Ok(_) => "Done", Err(e) => e }); o }
    fn call(&self, r: &Repo, url: &str, accept: &str, body: Option<(&Value, u32)>) -> Result<String, Trouble> {
        let k = format!("{}/{}", r.host, if r.devops() { "" } else { &r.owner }); let had = self.held.lock().unwrap().iter().find(|h| h.0 == k).map(|h| h.1.clone()); let token = match had { Some(t) => t, None => { let t = (self.tokens)(r).map_err(|e| Trouble::new(How::Denied, e))?; self.held.lock().unwrap().push((k, t.clone())); t } }; let mut last = Trouble::new(How::Failed, "It kept failing.");
        for go in 0..body.map_or(3, |b| b.1) {
            let auth = format!("Bearer {token}"); let mut x = match body { None => self.a.get(url).header("Authorization", auth).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28").call(), Some((b, _)) => self.a.post(url).header("Authorization", auth).header("Accept", accept).header("X-GitHub-Api-Version", "2022-11-28").send_json(b) }.map_err(azure::unreached)?; let code = x.status().as_u16(); let head = |n: &str| x.headers().get(n).and_then(|h| h.to_str().ok()).unwrap_or("").to_string(); let (sso, left) = (head("x-github-sso"), head("x-ratelimit-remaining")); let html = head("content-type").contains("text/html");
            let body = x.body_mut().with_config().limit(100 << 20).read_to_string().map_err(|_| Trouble::new(How::Failed, "The answer was cut off or made no sense.")); let who = if r.devops() { "Azure DevOps" } else { "GitHub" };
            match code {
                // Azure DevOps shows a sign-in page rather than saying no.
                200 | 201 if !(r.devops() && html) => return body, 200 | 203 | 302 | 401 => return Err(Trouble::new(How::Denied, format!("{who} doesn't accept this sign-in.{}", if r.devops() { " It has to be an account from the organization's own tenant." } else { "" }))),
                403 if !sso.is_empty() => return Err(Trouble::new(How::Denied, "The organization wants you to approve this sign-in for single sign-on. In Setup, sign in to GitHub again and choose the organization.")), 403 | 429 if left == "0" || code == 429 => return Err(Trouble::new(How::Failed, format!("{who} says it's been asked too much. Read again in an hour."))), 403 => return Err(Trouble::new(How::Denied, "You don't have permission.")),
                404 => return Err(Trouble::new(How::Hidden, format!("{who} says it isn't there. It says the same about things you aren't allowed to see."))), c @ (400 | 409 | 422) if body.is_ok() => { let v: Value = serde_json::from_str(body.as_deref().unwrap_or("")).unwrap_or(Value::Null); let m = v["errors"][0]["message"].as_str().or(v["message"].as_str()).unwrap_or(""); return Err(Trouble::new(How::Failed, format!("{who} wouldn't take it (error {c}). It said: {}", m.chars().take(300).collect::<String>()))); } c => { last = Trouble::new(How::Failed, format!("{who} answered with error {c}.")); if self.fake.is_none() { thread::sleep(std::time::Duration::from_secs(1 << go)); } }
            }
        }
        Err(last)
    }
    pub fn json(&self, r: &Repo, path: &str) -> Result<Value, Trouble> { self.get(r, path, "application/json").and_then(sense) }
    pub fn list(&self, r: &Repo, path: &str, key: &str) -> Answer<Value> { match self.json(r, path) { Err(t) => Answer::no(t), Ok(v) => match (if key.is_empty() { &v } else { &v[key] }).as_array() { Some(a) => Answer::got(a.clone()), None => Answer::no(Trouble::new(How::Failed, "The answer had no list in it.")) } } }
    /// Who this sign-in is on GitHub.
    pub fn me(&self, r: &Repo) -> Result<String, Trouble> { if r.devops() { let b = self.base(r); let root = if self.fake.is_some() { b.as_str() } else { b.rsplit_once('/').map_or("", |x| x.0) }; let v = sense(self.call(r, &format!("{root}/_apis/connectionData?api-version=7.1-preview.1"), "application/json", None)?)?; return v["authenticatedUser"]["properties"]["Account"]["$value"].as_str().map(String::from).ok_or_else(|| Trouble::new(How::Failed, "Azure DevOps didn't say who's signed in.")); } let b = self.base(r); let root = b.split("/repos/").next().unwrap_or(""); let v = sense(self.call(r, &format!("{root}/user"), "application/json", None)?)?; v["login"].as_str().map(String::from).ok_or_else(|| Trouble::new(How::Failed, "GitHub didn't say who's signed in.")) }
    /// The commit a branch is at.
    pub fn head(&self, r: &Repo, branch: &str) -> Result<String, Trouble> {
        let v = if r.devops() { let v = self.json(r, &format!("/_apis/git/repositories/{}/refs?filter=heads/{}&api-version=7.1", coded(&r.name), coded(branch)))?; let want = format!("refs/heads/{branch}"); v["value"].as_array().into_iter().flatten().find(|x| x["name"] == want.as_str()).map(|x| t(&x["objectId"])) } else { self.json(r, &format!("/git/ref/heads/{}", coded(branch).replace("%2F", "/")))?["object"]["sha"].as_str().map(String::from) }; v.filter(|s| !s.is_empty()).ok_or_else(|| Trouble::new(How::Failed, format!("It doesn't say where {branch} is.")))
    }
    /// One commit on a new branch. Files are (path, new, text).
    pub fn commit(&self, y: &Leave, r: &Repo, head: &str, branch: &str, message: &str, files: &[(String, bool, String)]) -> Result<(), String> {
        if !branch.starts_with("runecloud/") { return Err("RuneCloud only writes to branches of its own.".into()); }
        if r.devops() { let ch: Vec<Value> = files.iter().map(|(p, new, s)| json!({ "changeType": if *new { "add" } else { "edit" }, "item": { "path": format!("/{p}") }, "newContent": { "content": s, "contentType": "rawtext" } })).collect(); return self.write(y, r, &format!("/_apis/git/repositories/{}/pushes?api-version=7.1", coded(&r.name)), &json!({ "refUpdates": [{ "name": format!("refs/heads/{branch}"), "oldObjectId": head }], "commits": [{ "comment": message, "changes": ch }] })).map(|_| ()); }
        let base = self.json(r, &format!("/git/commits/{head}")).map_err(|e| e.why)?; let sha = |v: Value| v["sha"].as_str().map(String::from).ok_or("GitHub's answer made no sense.".to_string()); let tree = sha(self.write(y, r, "/git/trees", &json!({ "base_tree": base["tree"]["sha"], "tree": files.iter().map(|(p, _, s)| json!({ "path": p, "mode": "100644", "type": "blob", "content": s })).collect::<Vec<_>>() }))?)?; let c = sha(self.write(y, r, "/git/commits", &json!({ "message": message, "tree": tree, "parents": [head] }))?)?; self.write(y, r, "/git/refs", &json!({ "ref": format!("refs/heads/{branch}"), "sha": c })).map(|_| ())
    }
    /// Always a draft. If drafts aren't allowed, it isn't opened as anything else.
    #[allow(clippy::too_many_arguments)] pub fn open_draft(&self, y: &Leave, r: &Repo, from: &str, to: &str, title: &str, body: &str, item: Option<u64>) -> Result<(u64, String), String> {
        if r.devops() { let v = self.write(y, r, &format!("/_apis/git/repositories/{}/pullrequests?api-version=7.1", coded(&r.name)), &json!({ "sourceRefName": format!("refs/heads/{from}"), "targetRefName": format!("refs/heads/{to}"), "title": title, "description": body.chars().take(3900).collect::<String>(), "isDraft": true, "workItemRefs": item.map(|i| json!({ "id": i.to_string() })).into_iter().collect::<Vec<_>>() }))?; let n = v["pullRequestId"].as_u64().ok_or("Azure DevOps' answer made no sense.")?; return Ok((n, format!("{}/pullrequest/{n}", r.url()))); }
        let v = self.write(y, r, "/pulls", &json!({ "title": title, "head": from, "base": to, "body": body, "draft": true }))?; Ok((v["number"].as_u64().ok_or("GitHub's answer made no sense.")?, t(&v["html_url"])))
    }
    pub fn comment(&self, y: &Leave, r: &Repo, id: u64, text: &str, url: &str) -> Result<(), String> { let h = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;"); if r.devops() { self.write(y, r, &format!("/_apis/wit/workItems/{id}/comments?api-version=7.1-preview.4"), &json!({ "text": format!("{}<br><a href=\"{url}\">{}</a>", h(text), h(url)) })) } else { self.write(y, r, &format!("/issues/{id}/comments"), &json!({ "body": format!("{text}\n\n{url}") })) }.map(|_| ()) }
    /// How a pull request ended, who ended it and when. The time is 0 while it's open.
    pub fn outcome(&self, r: &Repo, n: u64) -> Result<(String, String, i64), Trouble> {
        if r.devops() { let v = self.json(r, &format!("/_apis/git/repositories/{}/pullrequests/{n}?api-version=7.1", coded(&r.name)))?; let yes: Vec<String> = v["reviewers"].as_array().into_iter().flatten().filter(|x| x["vote"].as_i64().unwrap_or(0) > 0).map(|x| t(&x["displayName"])).collect(); return Ok(match v["status"].as_str().unwrap_or("") { "completed" => (if yes.is_empty() { "Merged".into() } else { format!("Merged, approved by {}", yes.join(", ")) }, t(&v["closedBy"]["displayName"]), when(&v["closedDate"])), "abandoned" => ("Closed without merging".into(), t(&v["closedBy"]["displayName"]), when(&v["closedDate"])), _ => (if v["isDraft"] == true { "Draft".into() } else { "Waiting for review".into() }, String::new(), 0) }); }
        let v = self.json(r, &format!("/pulls/{n}"))?; Ok(if v["merged"] == true { let yes = self.json(r, &format!("/pulls/{n}/reviews?per_page=100")).ok().map_or(vec![], |a| { let mut n: Vec<String> = a.as_array().into_iter().flatten().filter(|x| x["state"] == "APPROVED").map(|x| t(&x["user"]["login"])).collect(); n.sort(); n.dedup(); n }); (if yes.is_empty() { "Merged".into() } else { format!("Merged, approved by {}", yes.join(", ")) }, t(&v["merged_by"]["login"]), when(&v["merged_at"])) } else if v["state"] == "closed" { ("Closed without merging".into(), String::new(), when(&v["closed_at"])) } else { (if v["draft"] == true { "Draft".into() } else { "Waiting for review".into() }, String::new(), 0) })
    }
    /// Who approved the pull request a commit came in with. The person who wrote it doesn't count.
    pub fn approvers(&self, r: &Repo, sha: &str) -> Result<Vec<String>, Trouble> {
        if r.devops() { let v = self.ask(r, &format!("/_apis/git/repositories/{}/pullrequestquery?api-version=7.1", coded(&r.name)), &json!({ "queries": [{ "type": "lastMergeCommit", "items": [sha] }] }))?; let mut o = vec![]; for p in v["results"].as_array().into_iter().flatten().flat_map(|x| x[sha].as_array().into_iter().flatten()).filter(|p| p["status"] == "completed") { let by = &p["createdBy"]["uniqueName"]; o.extend(p["reviewers"].as_array().into_iter().flatten().filter(|x| x["vote"].as_i64().unwrap_or(0) >= 5 && x["uniqueName"] != *by && x["isContainer"] != true).map(|x| t(&x["uniqueName"]))); } return Ok(o); }
        let v = self.json(r, &format!("/commits/{sha}/pulls"))?; let mut o = vec![]; for p in v.as_array().into_iter().flatten().filter(|p| !p["merged_at"].is_null()) { let by = &p["user"]["login"]; let n = p["number"].as_u64().unwrap_or(0); let a = self.json(r, &format!("/pulls/{n}/reviews?per_page=100"))?; let mut last: Vec<(String, bool)> = vec![]; /* Only someone's last word counts. */ for x in a.as_array().into_iter().flatten().filter(|x| x["user"]["login"] != *by && x["state"] != "COMMENTED") { let n = t(&x["user"]["login"]); last.retain(|l| l.0 != n); last.push((n, x["state"] == "APPROVED")); } o.extend(last.into_iter().filter(|l| l.1).map(|l| l.0)); } Ok(o)
    }
    /// The branch everything is merged to.
    pub fn branch(&self, r: &Repo) -> Answer<String> { let (p, k) = if r.devops() { (format!("/_apis/git/repositories/{}?api-version=7.1", coded(&r.name)), "defaultBranch") } else { (String::new(), "default_branch") }; match self.json(r, &p) { Err(t) => Answer::no(t), Ok(v) => match v[k].as_str() { Some(b) => Answer::got(vec![b.trim_start_matches("refs/heads/").into()]), None => Answer::no(Trouble::new(How::Failed, "It doesn't say which branch is the main one. It may be empty.")) } } }
    /// Every file in it, as (path, what to ask for it by).
    pub fn files(&self, r: &Repo, branch: &str) -> Answer<(String, String)> {
        if r.devops() { return self.list(r, &format!("/_apis/git/repositories/{}/items?recursionLevel=Full&versionDescriptor.versionType=branch&versionDescriptor.version={}&api-version=7.1", coded(&r.name), coded(branch)), "value").map(|f| (f["isFolder"] != true).then(|| { let p = t(&f["path"]); (p.trim_start_matches('/').to_string(), p) })); }
        match self.json(r, &format!("/git/trees/{}?recursive=1", coded(branch))) { Err(e) => Answer::no(e), Ok(v) => match v["tree"].as_array() { None => Answer::no(Trouble::new(How::Failed, "The answer had no list in it.")), Some(a) => { let f = a.iter().filter(|f| f["type"] == "blob").map(|f| (t(&f["path"]), t(&f["sha"]))).collect(); if v["truncated"] == true { Answer::some(f, Trouble::new(How::Partial, "The repo has more files than GitHub will list at once.")) } else { Answer::got(f) } } } }
    }
    pub fn text(&self, r: &Repo, branch: &str, key: &str) -> Result<String, Trouble> { if r.devops() { self.get(r, &format!("/_apis/git/repositories/{}/items?path={}&versionDescriptor.versionType=branch&versionDescriptor.version={}&$format=octetStream&api-version=7.1", coded(&r.name), coded(key), coded(branch)), "application/octet-stream") } else { self.get(r, &format!("/git/blobs/{key}"), "application/vnd.github.raw+json") } }
    pub fn pulls(&self, r: &Repo) -> Answer<Pull> {
        if r.devops() { return self.list(r, &format!("/_apis/git/repositories/{}/pullrequests?searchCriteria.status=active&$top=100&api-version=7.1", coded(&r.name)), "value").map(|p| { let n = p["pullRequestId"].as_u64()?; Some(Pull { n, title: t(&p["title"]), by: t(&p["createdBy"]["displayName"]), at: when(&p["creationDate"]), draft: p["isDraft"] == true, sha: t(&p["lastMergeSourceCommit"]["commitId"]), url: format!("{}/pullrequest/{n}", r.url()), check: None }) }); }
        self.list(r, "/pulls?state=open&per_page=100", "").map(|p| Some(Pull { n: p["number"].as_u64()?, title: t(&p["title"]), by: t(&p["user"]["login"]), at: when(&p["created_at"]), draft: p["draft"] == true, sha: t(&p["head"]["sha"]), url: t(&p["html_url"]), check: None }))
    }
    pub fn runs(&self, r: &Repo) -> Answer<Run> {
        if r.devops() {
            let id = match self.json(r, &format!("/_apis/git/repositories/{}?api-version=7.1", coded(&r.name))) { Ok(v) => t(&v["id"]), Err(e) => return Answer::no(e) }; return self.list(r, &format!("/_apis/build/builds?repositoryId={}&repositoryType=TfsGit&queryOrder=queueTimeDescending&$top=100&api-version=7.1", coded(&id)), "value").map(|b| { let br = t(&b["sourceBranch"]); let pull = br.strip_prefix("refs/pull/").and_then(|x| x.split('/').next()?.parse().ok()).unwrap_or(0);
                Some(Run { name: t(&b["definition"]["name"]), branch: br.trim_start_matches("refs/heads/").into(), sha: t(&b["sourceVersion"]), pull, state: match (b["status"].as_str().unwrap_or(""), b["result"].as_str().unwrap_or("")) { ("completed", "succeeded") => State::Good, ("completed", "canceled") => State::Stopped, ("completed", _) => State::Bad, _ => State::Going }, at: when(&b["queueTime"]), by: t(&b["requestedFor"]["displayName"]), url: t(&b["_links"]["web"]["href"]) }) });
        }
        self.list(r, "/actions/runs?per_page=100", "workflow_runs").map(|b| (!b["path"].as_str().unwrap_or("").contains("dependabot")).then(|| Run { name: t(&b["name"]), branch: t(&b["head_branch"]), sha: t(&b["head_sha"]), pull: b["pull_requests"][0]["number"].as_u64().unwrap_or(0), state: match (b["status"].as_str().unwrap_or(""), b["conclusion"].as_str().unwrap_or("")) { ("completed", "success") => State::Good, ("completed", "cancelled" | "skipped" | "neutral" | "stale") => State::Stopped, ("completed", "action_required") | ("waiting", _) => State::Waiting, ("completed", _) => State::Bad, _ => State::Going }, at: when(&b["created_at"]), by: t(&b["actor"]["login"]), url: t(&b["html_url"]) }))
    }
}

fn sense(s: String) -> Result<Value, Trouble> { serde_json::from_str(&s).map_err(|_| Trouble::new(How::Failed, "The answer was cut off or made no sense.")) }
/// Something declared in the code.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Block { pub kind: String, pub name: String, pub file: String, pub line: usize }
/// Where the code says its state is kept. Empty parts are filled in somewhere RuneCloud can't see, like a pipeline's settings.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)] pub struct Backend { pub kind: String, pub account: String, pub container: String, pub file: String }
/// Files worth opening.
pub fn wanted(p: &str) -> bool { let l = p.to_lowercase(); let f = l.rsplit('/').next().unwrap_or(""); !l.contains(".terraform/") && (f.ends_with(".tf") || f.ends_with(".tofu") || f.ends_with(".tfbackend") || f == "backend.hcl" || f.ends_with(".yml") || f.ends_with(".yaml")) && (!(f.ends_with(".yml") || f.ends_with(".yaml")) || l.starts_with(".github/workflows/") || l.contains("pipeline") || l.starts_with(".azuredevops/")) }
/// The code without comments, with every line kept, so line numbers still count.
pub(crate) fn bare(s: &str) -> String {
    let mut o = String::new(); let (mut block, mut end): (bool, Option<String>) = (false, None);
    for l in s.lines() {
        if let Some(e) = &end { if l.trim() == e { end = None; } o.push('\n'); continue; } let b: Vec<char> = l.chars().collect(); let (mut i, mut q) = (0, false); let from = o.len();
        while i < b.len() { let two = |a, c| b[i] == a && b.get(i + 1) == Some(&c); if block { if two('*', '/') { block = false; i += 1; } } else if q { o.push(b[i]); if b[i] == '\\' { i += 1; if let Some(c) = b.get(i) { o.push(*c); } } else if b[i] == '"' { q = false; } } else if b[i] == '#' || two('/', '/') { break; } else if two('/', '*') { block = true; i += 1; } else { if b[i] == '"' { q = true; } o.push(b[i]); } i += 1; }
        // A heredoc can hold anything, even something that looks like code.
        if let Some(h) = o[from..].rfind("<<").filter(|_| !q) { let w = o[from + h + 2..].trim().trim_start_matches('-').to_string(); if !w.is_empty() && w.chars().all(|c| c.is_alphanumeric() || c == '_') { end = Some(w); } } o.push('\n');
    } o
}
/// The words in quotes on a line that starts with this one.
fn labels<'a>(l: &'a str, word: &str) -> Option<Vec<&'a str>> { let r = l.trim_start().strip_prefix(word)?; if !r.starts_with([' ', '"', '\t']) { return None; } Some(r.split('"').skip(1).step_by(2).collect()) }
/// `name = "value"`, or `name=value` in a pipeline. A value that's worked out elsewhere doesn't count.
fn set(l: &str, name: &str) -> Option<String> { let r = l[l.find(name)? + name.len()..].trim_start().trim_start_matches('"').trim_start(); let r = r.strip_prefix('=').or(r.strip_prefix(':'))?.trim_start().trim_start_matches(['"', '\'']); let v: String = r.chars().take_while(|c| c.is_ascii_alphanumeric() || "-_$".contains(*c)).collect(); let after = r[v.len()..].chars().next(); (!v.is_empty() && !v.contains('$') && !matches!(after, Some('.' | '{' | '('))).then_some(v) }
/// What a file declares, and where it says the state is.
pub fn scan(file: &str, s: &str) -> (Vec<Block>, Vec<Backend>) {
    let (mut b, mut k) = (vec![], vec![]); let l = file.to_lowercase(); if !(l.ends_with(".tf") || l.ends_with(".tofu")) { let one = |n| s.lines().filter(|l| !l.trim_start().starts_with('#')).find_map(|l| set(l, n)).unwrap_or_default(); let a = one("storage_account_name"); if !a.is_empty() { k.push(Backend { kind: "azurerm".into(), account: a, container: one("container_name"), file: file.into() }); } return (b, k); }
    let code = bare(s); let (mut inside, mut depth): (Option<Backend>, i32) = (None, 0);
    for (n, l) in code.lines().enumerate() {
        if let Some(v) = labels(l, "resource") && let [kind, name, ..] = v[..] { b.push(Block { kind: kind.into(), name: name.into(), file: file.into(), line: n + 1 }); }
        if inside.is_none() { let kind = if let Some(v) = labels(l, "backend") { v.first().map(|x| x.to_string()) } else if l.trim_start().starts_with("cloud ") || l.trim_start().starts_with("cloud{") { Some("cloud".into()) } else { labels(l, "data").filter(|v| v.first() == Some(&"terraform_remote_state")).map(|_| "azurerm".into()) }; if let Some(kind) = kind { inside = Some(Backend { kind, file: file.into(), ..Default::default() }); depth = 0; } }
        if let Some(x) = &mut inside { if let Some(v) = set(l, "storage_account_name") { x.account = v; } if let Some(v) = set(l, "container_name") { x.container = v; } depth += l.matches('{').count() as i32 - l.matches('}').count() as i32; if depth <= 0 && l.contains('}') { let x = inside.take().unwrap(); if !k.contains(&x) { k.push(x); } } }
    } (b, k)
}

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn addresses() {
        let p = |s: &str| Repo::parse(s).map(|r| (r.host.clone(), r.full())); let ok = |h: &str, f: &str| Ok((h.to_string(), f.to_string()));
        for s in ["https://github.com/contoso/platform", "https://github.com/contoso/platform/tree/main/x?y#z", "git@github.com:contoso/platform.git", "github.com/contoso/platform/"] { assert_eq!(p(s), ok("github.com", "contoso/platform"), "{s}"); } assert_eq!(p("https://git.contoso.example/a/b"), ok("git.contoso.example", "a/b"));
        for s in ["https://dev.azure.com/contoso/Cloud%20Team/_git/platform", "https://me@dev.azure.com/contoso/Cloud%20Team/_git/platform", "https://contoso.visualstudio.com/Cloud%20Team/_git/platform", "https://contoso.visualstudio.com/DefaultCollection/Cloud%20Team/_git/platform"] { assert_eq!(p(s), ok(DEVOPS, "contoso/Cloud Team/platform"), "{s}"); } assert_eq!(p("https://dev.azure.com/contoso/_git/platform"), ok(DEVOPS, "contoso/platform"));
        for s in ["", "platform", "contoso/platform", "http://github.com/a/b", "https://github.com/contoso", "https://github.com/../b", "https://dev.azure.com/contoso/x", "file:///c/x", "https://git hub.com/a/b", "https://github.com/a/b%2F..%2Fc"] { assert!(p(s).is_err(), "{s}"); }
        assert_eq!(Repo::parse("https://dev.azure.com/contoso/Cloud%20Team/_git/platform").unwrap().url(), "https://dev.azure.com/contoso/Cloud%20Team/_git/platform"); assert_eq!(Repo::parse("https://github.com/a/b").unwrap().line("main", "x y/m.tf", 3), "https://github.com/a/b/blob/main/x%20y/m.tf#L3");
    }
    #[test] fn reads_code() {
        let (b, k) = scan("a/main.tf", "terraform {\n  backend \"azurerm\" {\n    storage_account_name = \"satfstate001\" # here\n    container_name = \"tfstate\"\n    key = \"x\"\n  }\n}\n/* resource \"a\" \"no\" {} */\nresource \"azurerm_key_vault\" \"kv\" {\n  storage_account_name = \"other\"\n}\n# resource \"b\" \"no\" {}\nlocals { x = <<-EOT\n  resource \"c\" \"no\" {}\n  EOT\n}\nresource \"azurerm_subnet\" \"s\" { x = \"a # b\" }\n");
        assert_eq!(b.iter().map(|b| (b.kind.as_str(), b.name.as_str(), b.line)).collect::<Vec<_>>(), [("azurerm_key_vault", "kv", 9), ("azurerm_subnet", "s", 17)]); assert_eq!((k.len(), k[0].account.as_str(), k[0].container.as_str()), (1, "satfstate001", "tfstate"));
        assert_eq!(scan("b.tf", "terraform {\n backend \"azurerm\" {}\n}\n").1[0], Backend { kind: "azurerm".into(), file: "b.tf".into(), ..Default::default() }); assert_eq!(scan("c.tf", "terraform {\n  cloud {\n organization = \"x\"\n }\n}").1[0].kind, "cloud"); assert_eq!(scan("d.tf", "backend \"azurerm\" {\n storage_account_name = var.x\n}").1[0].account, "");
        let y = scan(".github/workflows/p.yml", "run: terraform init -backend-config=\"storage_account_name=satfprod\" -backend-config=\"container_name=${{ vars.C }}\"").1; assert_eq!((y[0].account.as_str(), y[0].container.as_str()), ("satfprod", "")); assert!(scan("p.yml", "storage_account_name=$ACCOUNT").1.is_empty()); assert!(wanted("infra/main.tf") && wanted(".github/workflows/x.yml") && !wanted("docs/x.yml") && !wanted("a/.terraform/m/x.tf") && !wanted("x.tfvars"));
    }
}
