//! The programs RuneCloud leans on: whether they're here, whether they work, and getting them if not.
use crate::azure;
use serde_json::Value;
use std::{path::{Path, PathBuf}, process::{Command, Stdio}};

#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Kind { Azure, Terraform, Tofu, GitHub, Winget, PowerShell }
impl Kind {
    pub fn name(self) -> &'static str { match self { Kind::Azure => "Azure CLI", Kind::Terraform => "Terraform", Kind::Tofu => "OpenTofu", Kind::GitHub => "GitHub CLI", Kind::Winget => "winget", Kind::PowerShell => "PowerShell 7" } }
    fn file(self) -> &'static str { match self { Kind::Azure => if cfg!(windows) { "az.cmd" } else { "az" }, Kind::Terraform => if cfg!(windows) { "terraform.exe" } else { "terraform" }, Kind::Tofu => if cfg!(windows) { "tofu.exe" } else { "tofu" }, Kind::GitHub => if cfg!(windows) { "gh.exe" } else { "gh" }, Kind::Winget => "winget.exe", Kind::PowerShell => if cfg!(windows) { "pwsh.exe" } else { "pwsh" } } }
    /// What winget calls it.
    pub fn package(self) -> &'static str { match self { Kind::Azure => "Microsoft.AzureCLI", Kind::Terraform => "Hashicorp.Terraform", Kind::Tofu => "OpenTofu.Tofu", Kind::GitHub => "GitHub.cli", Kind::Winget => "", Kind::PowerShell => "Microsoft.PowerShell" } }
    /// The maker's own page, for when winget can't.
    pub fn page(self) -> &'static str { match self { Kind::Azure => "https://learn.microsoft.com/cli/azure/install-azure-cli-windows", Kind::Terraform => "https://developer.hashicorp.com/terraform/install", Kind::Tofu => "https://opentofu.org/docs/intro/install/", Kind::GitHub => "https://cli.github.com/", Kind::Winget => "https://learn.microsoft.com/windows/package-manager/winget/", Kind::PowerShell => "https://learn.microsoft.com/powershell/scripting/install/installing-powershell-on-windows" } }
}
/// A program that was just installed isn't on this process's PATH yet, so Windows is asked for its latest one too.
fn folders() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    #[cfg(windows)] {
        for p in registry_paths() { v.extend(std::env::split_paths(&p)); }
        for (base, rest) in [("ProgramFiles", r"Microsoft SDKs\Azure\CLI2\wbin"), ("ProgramFiles(x86)", r"Microsoft SDKs\Azure\CLI2\wbin"), ("ProgramFiles", "GitHub CLI"), ("ProgramFiles", r"PowerShell\7"), ("LOCALAPPDATA", r"Microsoft\WinGet\Links"), ("LOCALAPPDATA", r"Microsoft\WindowsApps")] { if let Some(b) = std::env::var_os(base) { v.push(PathBuf::from(b).join(rest)); } }
    }
    // A relative one would mean whatever folder we happen to be in, like the one a plan came from.
    v.retain(|p| p.is_absolute()); v
}
#[cfg(windows)] fn registry_paths() -> Vec<String> {
    use windows_sys::Win32::System::Registry::*; let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>(); let mut out = vec![];
    for (root, key) in [(HKEY_CURRENT_USER, "Environment"), (HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment")] {
        let mut b = vec![0u16; 32768]; let mut n = (b.len() * 2) as u32; if unsafe { RegGetValueW(root, w(key).as_ptr(), w("Path").as_ptr(), RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, std::ptr::null_mut(), b.as_mut_ptr().cast(), &mut n) } == 0 { b.truncate(n as usize / 2); while b.last() == Some(&0) { b.pop(); } out.push(String::from_utf16_lossy(&b)); }
    }
    out
}
/// Winget's own entry is a stand-in that can be run but not looked at, so being there has to be enough.
pub fn find(k: Kind) -> Option<PathBuf> {
    if crate::demo::on() { return None; }
    #[cfg(feature = "drive")] if std::env::var("RUNECLOUD_WITHOUT").is_ok_and(|x| x.split(',').any(|x| x == k.name())) { return None; }
    folders().into_iter().map(|d| d.join(k.file())).find(|p| if k == Kind::Winget { p.symlink_metadata().is_ok() } else { p.is_file() })
}
/// Ready to run without a window, or none if it isn't here.
pub fn command(k: Kind) -> Option<Command> { let mut c = Command::new(find(k)?); c.stdin(Stdio::null()); hide(&mut c); Some(c) }
pub(crate) fn hide(_c: &mut Command) { #[cfg(windows)] { use std::os::windows::process::CommandExt; _c.creation_flags(0x0800_0000); } }

#[derive(Debug, Clone, Default, PartialEq)] pub enum Tool { #[default] Missing, Broken { at: PathBuf, why: String }, Ready { at: PathBuf, version: String } }
impl Tool { pub fn ready(&self) -> bool { matches!(self, Tool::Ready { .. }) } }
/// Runs it, because a file with the right name isn't proof that it works.
pub fn look(k: Kind) -> Tool {
    let Some(at) = find(k) else { return Tool::Missing }; let mut c = Command::new(&at); c.stdin(Stdio::null()).env("CHECKPOINT_DISABLE", "1"); hide(&mut c); match k { Kind::Azure => c.args(["version", "-o", "json"]), Kind::GitHub | Kind::PowerShell => c.arg("--version"), _ => c.args(["version", "-json"]) };
    match c.output() { Err(e) => Tool::Broken { at, why: e.to_string() }, Ok(o) => match version(k, &o.stdout).filter(|_| o.status.success()) { Some(version) => Tool::Ready { at, version }, None => Tool::Broken { at, why: String::from_utf8_lossy(&o.stderr).lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("It didn't say which version it is.").chars().take(300).collect() } } }
}
fn version(k: Kind, b: &[u8]) -> Option<String> { if k == Kind::GitHub { return String::from_utf8_lossy(b).split_whitespace().nth(2).map(String::from); } if k == Kind::PowerShell { return String::from_utf8_lossy(b).trim().strip_prefix("PowerShell ").map(String::from); } let v: Value = serde_json::from_slice(b).ok()?; v[if k == Kind::Azure { "azure-cli" } else { "terraform_version" }].as_str().map(String::from) }

#[derive(Debug, Clone, Default, PartialEq)] pub enum Sign { #[default] Unknown, Out, /** The Azure CLI remembers someone, but Microsoft won't take that sign-in any more. */ Stale { who: azure::Who, why: String }, Trouble(String), In(azure::Who) }
#[derive(Debug, Clone, Default, PartialEq)] pub struct Setup { pub azure: Tool, pub terraform: Tool, pub tofu: Tool, pub winget: bool, pub sign: Sign, pub github: Tool, /** Each GitHub address in use, and who's signed in there, or why nobody is. */ pub hosts: Vec<(String, Result<String, String>)> }
impl Setup {
    /// Looks at everything. It takes a few seconds, because the Azure CLI is slow to start.
    pub fn look(hosts: &[String]) -> Self {
        std::thread::scope(|s| { let g = s.spawn(|| { let t = look(Kind::GitHub); let h = hosts.iter().map(|h| (h.clone(), github(h))).collect::<Vec<_>>(); (t, h) }); let (t, o) = (s.spawn(|| look(Kind::Terraform)), s.spawn(|| look(Kind::Tofu))); let azure = look(Kind::Azure); let sign = if azure.ready() { azure::signed() } else { Sign::Unknown }; let (github, hosts) = g.join().unwrap_or_default(); Self { github, hosts, azure, sign, terraform: t.join().unwrap_or_default(), tofu: o.join().unwrap_or_default(), winget: find(Kind::Winget).is_some() } })
    }
    pub fn plans(&self) -> bool { self.terraform.ready() || self.tofu.ready() }
    /// How many of the steps are still to do.
    pub fn left(&self, no_plans: bool) -> usize { usize::from(!self.azure.ready()) + usize::from(!self.plans() && !no_plans) + usize::from(!matches!(self.sign, Sign::In(_))) + usize::from(!self.hosts.is_empty() && !self.github.ready()) + self.hosts.iter().filter(|h| h.1.is_err()).count() }
}
/// Who's signed in to GitHub there. It asks GitHub, because a kept sign-in may have run out.
fn github(host: &str) -> Result<String, String> { let mut c = command(Kind::GitHub).ok_or("This comes after the GitHub CLI.")?; let o = c.args(["api", "user", "--hostname", host, "--jq", ".login"]).output().map_err(|e| e.to_string())?; let s = String::from_utf8_lossy(&o.stdout).trim().to_string(); if o.status.success() && !s.is_empty() { return Ok(s); } let e = String::from_utf8_lossy(&o.stderr); Err(if e.contains("gh auth login") || e.contains("not logged") { "Nobody is signed in.".into() } else { e.lines().next().unwrap_or("Nobody is signed in.").chars().take(200).collect() }) }
/// GitHub's own sign-in, in a window of its own.
pub fn github_sign_in(host: &str) -> Result<(), String> { let mut c = Command::new(find(Kind::GitHub).ok_or("The GitHub CLI isn't on this PC.")?); c.args(["auth", "login", "--hostname", host, "--git-protocol", "https", "--skip-ssh-key", "--web"]); #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x10); } match c.status() { Ok(s) if s.success() => Ok(()), Ok(_) => Err("The GitHub sign-in was closed or didn't work.".into()), Err(e) => Err(e.to_string()) } }
/// Has winget install something, in a window of its own, so its questions and its progress can be seen and answered there.
pub fn install(k: Kind) -> Result<(), String> {
    let Some(w) = find(Kind::Winget) else { return Err(format!("Windows' installer, winget, isn't on this PC. Get {} from its own page instead.", k.name())) };
    let mut c = Command::new(w); c.args(["install", "--exact", "--id", k.package(), "--source", "winget"]);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x10); }
    let s = c.status().map_err(|e| format!("The installer wouldn't start: {e}"))?;
    // What counts is whether it's here and works. Winget also ends with an error when there was nothing to do.
    match look(k) { Tool::Ready { .. } => Ok(()), Tool::Broken { why, .. } => Err(format!("{} was installed but doesn't work yet: {why}", k.name())), Tool::Missing if s.success() => Err(format!("The installer finished, but {} isn't where RuneCloud can find it. Signing out of Windows and back in may be enough.", k.name())), Tool::Missing => Err(format!("{} wasn't installed. It was cancelled, or this PC doesn't allow it (code {:#X}). If your company manages this PC, ask IT for it, then choose Check again.", k.name(), s.code().unwrap_or(-1))) }
}
/// Azure PowerShell. It's optional, and its sign-in is its own, apart from the Azure CLI's.
#[derive(Debug, Clone, Default, PartialEq)] pub struct Power { /** PowerShell 7, or the one that comes with Windows. */ pub seven: bool, pub shell: String, pub module: String, /** The old module, which can't share a PowerShell with the new one. */ pub old: bool, /** Whether this PC lets it run scripts, which the modules are. */ pub scripts: bool, pub who: String, pub sub: String, pub trouble: String }
pub(crate) fn power_at() -> Option<(PathBuf, bool)> { if crate::demo::on() { return None; } if let Some(p) = find(Kind::PowerShell) { return Some((p, true)); } if !cfg!(windows) { return None; } let p = PathBuf::from(std::env::var_os("SystemRoot")?).join(r"System32\WindowsPowerShell\v1.0\powershell.exe"); p.is_file().then_some((p, false)) }
const LOOK: &str = "$m = Get-Module -ListAvailable Az.Accounts | Sort-Object Version -Descending | Select-Object -First 1; $c = $null; if ($m) { try { Import-Module Az.Accounts -ErrorAction Stop; $c = Get-AzContext } catch {} }; @{ shell = [string]$PSVersionTable.PSVersion; module = [string]$m.Version; old = [bool](Get-Module -ListAvailable AzureRM.Profile); policy = [string](Get-ExecutionPolicy); who = [string]$c.Account.Id; sub = [string]$c.Subscription.Name } | ConvertTo-Json -Compress";
pub fn power() -> Power { let Some((at, seven)) = power_at() else { return Power { trouble: if crate::demo::on() { crate::demo::NO } else { "There's no PowerShell on this PC." }.into(), ..Default::default() } }; let mut c = Command::new(at); c.stdin(Stdio::null()).args(["-NoProfile", "-NonInteractive", "-Command", LOOK]); hide(&mut c); match c.output() { Err(e) => Power { seven, trouble: e.to_string(), ..Default::default() }, Ok(o) => powered(&o.stdout, seven).unwrap_or_else(|| Power { seven, trouble: String::from_utf8_lossy(&o.stderr).lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("PowerShell gave no answer.").chars().take(300).collect(), ..Default::default() }) } }
fn powered(b: &[u8], seven: bool) -> Option<Power> { let v: Value = serde_json::from_str(String::from_utf8_lossy(b).lines().rev().find(|l| l.starts_with('{'))?).ok()?; let t = |k: &str| v[k].as_str().unwrap_or("").to_string(); Some(Power { seven, shell: t("shell"), module: t("module"), old: v["old"] == true, scripts: !["Restricted", "AllSigned"].contains(&t("policy").as_str()), who: t("who"), sub: t("sub"), trouble: String::new() }) }
/// Gets Microsoft's modules from their own gallery, for this person only, in a window of its own.
pub fn install_modules() -> Result<(), String> {
    let (at, _) = power_at().ok_or("There's no PowerShell on this PC.")?; let mut c = Command::new(at); c.args(["-NoProfile", "-Command", "Write-Host 'Getting Azure PowerShell from the PowerShell Gallery. It takes a few minutes, and may ask you to trust the gallery.'; Install-Module -Name Az -Scope CurrentUser -Repository PSGallery"]);
    #[cfg(windows)] { use std::os::windows::process::CommandExt; c.creation_flags(0x10); } c.status().map_err(|e| format!("PowerShell wouldn't start: {e}"))?; let p = power(); if p.module.is_empty() { Err("Azure PowerShell wasn't installed. It was cancelled, or this PC or its network doesn't allow it. If your company manages this PC, ask IT for it.".into()) } else { Ok(()) }
}
/// The folder a program is in, to show.
pub fn folder(p: &Path) -> String { p.parent().map(|p| p.display().to_string()).unwrap_or_default() }

#[cfg(test)] mod tests {
    use super::*;
    #[test] fn versions() { assert_eq!(version(Kind::Azure, br#"{"azure-cli":"2.94.1","extensions":{}}"#).as_deref(), Some("2.94.1")); assert_eq!(version(Kind::Terraform, br#"{"terraform_version":"1.17.3","platform":"x"}"#).as_deref(), Some("1.17.3")); assert_eq!(version(Kind::Tofu, b"nope"), None); assert_eq!(version(Kind::GitHub, b"gh version 2.99.0 (2026-11-02)\nhttps://x").as_deref(), Some("2.99.0")); }
    #[test] fn what_is_left() { let ok = Tool::Ready { at: "x".into(), version: "1".into() }; let mut s = Setup::default(); assert_eq!((s.left(false), s.left(true)), (3, 2)); s.tofu = ok.clone(); assert_eq!(s.left(false), 2); s.azure = ok; assert_eq!(s.left(false), 1); s.sign = Sign::Stale { who: Default::default(), why: String::new() }; assert_eq!(s.left(false), 1); s.sign = Sign::In(Default::default()); assert_eq!(s.left(false), 0); s.hosts = vec![("github.com".into(), Err("no".into()))]; assert_eq!(s.left(false), 2); }
    #[test] fn azure_powershell() { let p = powered(b"noise\r\n{\"shell\":\"7.6.1\",\"module\":\"4.0.2\",\"old\":false,\"policy\":\"RemoteSigned\",\"who\":\"me@x\",\"sub\":\"one\"}\r\n", true).unwrap(); assert!(p.scripts && p.seven && p.module == "4.0.2" && p.who == "me@x"); assert!(!powered(br#"{"policy":"Restricted"}"#, false).unwrap().scripts); assert!(powered(b"", true).is_none()); assert_eq!(version(Kind::PowerShell, b"PowerShell 7.6.1\r\n").as_deref(), Some("7.6.1")); }
    #[test] fn only_whole_paths() { assert!(folders().iter().all(|p| p.is_absolute())); }
}
