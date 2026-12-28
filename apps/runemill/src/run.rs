//! Runs ffmpeg, follows it, and doesn't trust what comes out until it has been checked.
use crate::{plan::{Engine, Plan}, probe::{Media, arg, look}};
use std::{io::{BufRead, BufReader, Read}, path::Path, process::{Child, Command, Stdio}, sync::{Arc, Mutex}, thread};

#[derive(Clone, Copy, Debug, Default)]
pub struct Beat { /** From 0 to 1. */ pub done: f64, /** Times faster than playing it. */ pub speed: f64 }
/// What's running, and whether someone has said stop. Stop counts even before ffmpeg has started.
#[derive(Default)]
pub struct Grip { child: Option<Child>, stopped: bool }
pub type Hold = Arc<Mutex<Grip>>;

fn quiet(c: &mut Command) -> &mut Command {
    #[cfg(unix)] { use std::os::unix::process::CommandExt; unsafe { c.pre_exec(|| { libc::nice(10); #[cfg(target_os = "linux")] libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGKILL); Ok(()) }); } } c
}
/// Which graphics cards can really convert here. Asks by trying, since a card being there doesn't mean it works.
pub fn engines() -> Vec<Engine> {
    let try_it = |x: &[&str]| { let mut c = Command::new("ffmpeg"); c.args(["-v", "error", "-nostdin"]).args(x).args(["-f", "null", "-"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()); quiet(&mut c).status().is_ok_and(|s| s.success()) };
    let src = ["-f", "lavfi", "-i", "color=black:s=640x360:r=25:d=0.4"]; let mut v = vec![Engine::Cpu]; let with = |before: &[&str], after: &[&str]| { let mut a = before.to_vec(); a.extend(src); a.extend(after); try_it(&a) };
    if with(&[], &["-vf", "format=nv12", "-c:v", "h264_nvenc"]) { v.push(Engine::Nvidia); }
    if Path::new("/dev/dri/renderD128").exists() { if with(&[], &["-vf", "format=nv12", "-c:v", "h264_qsv"]) { v.push(Engine::Intel); } if with(&["-vaapi_device", "/dev/dri/renderD128"], &["-vf", "format=nv12,hwupload", "-c:v", "h264_vaapi"]) { v.push(Engine::Vaapi); } }
    v
}
/// Converts. `slice` takes only a piece: where it starts and how long it is, in seconds.
pub fn convert(from: &Path, to: &Path, p: &Plan, m: &Media, slice: Option<(f64, f64)>, hold: &Hold, mut beat: impl FnMut(Beat)) -> Result<(), String> {
    let mut c = Command::new("ffmpeg"); c.args(["-hide_banner", "-nostdin", "-y", "-v", "warning", "-progress", "pipe:1", "-nostats", "-protocol_whitelist", "file,pipe"]).args(&p.before);
    if let Some((at, _)) = slice { c.args(["-ss", &format!("{at:.2}")]); } c.arg("-i").arg(arg(from)); if let Some((_, n)) = slice { c.args(["-t", &format!("{n:.2}")]); }
    c.args(&p.args).arg(arg(to)).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut grip = hold.lock().unwrap(); if grip.stopped { return Err("Stopped.".into()); } let mut child = quiet(&mut c).spawn().map_err(|e| format!("ffmpeg couldn't start: {e}"))?; let (o, e) = (child.stdout.take().unwrap(), child.stderr.take().unwrap()); grip.child = Some(child); drop(grip);
    // Kept short: a damaged film can complain for hours.
    let log = thread::spawn(move || { let mut last: std::collections::VecDeque<String> = Default::default(); for l in BufReader::new(e).split(b'\n').map_while(Result::ok) { last.push_back(String::from_utf8_lossy(&l).chars().take(400).collect()); if last.len() > 40 { last.pop_front(); } } last });
    let whole = slice.map_or(m.seconds, |s| s.1).max(0.1); let mut b = Beat::default();
    for l in BufReader::new(o).lines().map_while(Result::ok) { match l.split_once('=') { Some(("out_time_us", v)) => if let Ok(v) = v.trim().parse::<f64>() { b.done = (v / 1e6 / whole).clamp(0., 1.); }, Some(("speed", v)) => if let Ok(v) = v.trim().trim_end_matches('x').parse() { b.speed = v; }, Some(("progress", _)) => beat(b), _ => {} } }
    let child = hold.lock().unwrap().child.take(); let status = match child { Some(mut c) => c.wait().map_err(|e| e.to_string())?, None => return Err("Stopped.".into()) }; let last = log.join().unwrap_or_default();
    if status.success() { return Ok(()); }
    let text = last.iter().rev().find(|l| !l.trim().is_empty() && !l.contains("Conversion failed")).cloned().unwrap_or_default(); let low = last.iter().map(|l| l.to_lowercase()).collect::<String>();
    Err(if low.contains("no space left") { "The output folder is full.".into() } else if low.contains("permission denied") { "RuneMill isn't allowed to write to the output folder. Check PUID and PGID.".into() } else { format!("ffmpeg stopped: {}", text.trim()) })
}
/// Stops whatever is running.
pub fn stop(h: &Hold) { let mut g = h.lock().unwrap(); g.stopped = true; if let Some(mut c) = g.child.take() { c.kill().ok(); c.wait().ok(); } }
/// Is the result whole? Its length must match, every track must be there, and its last stretch must play.
pub fn check(to: &Path, m: &Media, p: &Plan) -> Result<Media, String> {
    let r = look(to).map_err(|_| "What came out can't be read, so it was thrown away.".to_string())?;
    if m.seconds > 1. && (r.seconds - m.seconds).abs() > (m.seconds * 0.005).max(2.).min(m.seconds * 0.2) { return Err(format!("It came out {} long instead of {}, so it was thrown away. The original may be damaged.", long(r.seconds), long(m.seconds))); }
    let n = r.tracks.iter().filter(|t| t.kind != crate::probe::Kind::Other && !t.cover).count(); if n < p.tracks { return Err(format!("Only {n} of {} tracks came out, so it was thrown away.", p.tracks)); }
    let mut c = Command::new("ffmpeg"); c.args(["-v", "error", "-nostdin", "-xerror", "-sseof", "-8"]).arg("-i").arg(arg(to)).args(["-f", "null", "-"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::piped());
    let mut k = quiet(&mut c).spawn().map_err(|e| e.to_string())?; let mut s = String::new(); k.stderr.take().unwrap().take(4000).read_to_string(&mut s).ok(); if !k.wait().is_ok_and(|s| s.success()) { return Err("The end of what came out doesn't play, so it was thrown away.".into()); } Ok(r)
}
pub fn long(s: f64) -> String { let s = s as u64; if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{}:{:02}", s / 60, s % 60) } }
