use runemill::{mill::{Mill, films}, plan, preset::built_in, probe::look, run, web::{self, Web}};
use std::{net::SocketAddr, path::{Path, PathBuf}, sync::Arc};

fn env(k: &str) -> Option<String> { std::env::var(k).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty()) }
fn port() -> u16 { env("PORT").and_then(|p| p.parse().ok()).unwrap_or(8420) }
/// Containers start as root. Hand over to the person the files should belong to, and keep hold of the graphics card.
#[cfg(unix)] fn step_down(home: &Path) {
    use std::os::unix::fs::{MetadataExt, chown}; unsafe {
        if let Some(m) = env("UMASK").and_then(|m| u32::from_str_radix(&m, 8).ok()) { libc::umask(m as libc::mode_t); } if libc::geteuid() != 0 { return; }
        let id = |k| env(k).and_then(|v| v.parse::<u32>().ok()); let (Some(u), Some(g)) = (id("PUID"), id("PGID").or(id("PUID"))) else { return }; if u == 0 { return; }
        std::fs::create_dir_all(home).ok(); chown(home, Some(u), Some(g)).ok(); for f in std::fs::read_dir(home).into_iter().flatten().flatten() { chown(f.path(), Some(u), Some(g)).ok(); }
        let mut groups: Vec<libc::gid_t> = vec![g]; for f in std::fs::read_dir("/dev/dri").into_iter().flatten().flatten() { if let Ok(m) = f.metadata() && !groups.contains(&m.gid()) { groups.push(m.gid()); } }
        if libc::setgroups(groups.len() as _, groups.as_ptr()) != 0 || libc::setgid(g) != 0 || libc::setuid(u) != 0 { eprintln!("Couldn't switch to user {u}:{g}. Stopping rather than running as root."); std::process::exit(1); }
    }
}
#[cfg(not(unix))] fn step_down(_: &Path) {}
/// Without the page: runemill convert car /in /out
fn by_hand(a: &[String]) -> Result<(), String> {
    let help = || format!("Use it like this: runemill convert PRESET INPUT OUTPUT\nPresets: {}\nINPUT is a file or a folder, and its folders are kept.", built_in().iter().map(|p| p.id.clone()).collect::<Vec<_>>().join(", ")); let [name, from, to] = a else { return Err(help()) };
    let p = built_in().into_iter().find(|p| p.id == *name || p.name.eq_ignore_ascii_case(name)).ok_or_else(help)?; let from = PathBuf::from(from); let to = std::path::absolute(to).map_err(|e| e.to_string())?; let from = std::fs::canonicalize(&from).map_err(|_| "That input isn't there.")?; let (base, list) = if from.is_dir() { if to.starts_with(&from) { return Err("The output folder can't be inside the input folder.".into()); } (from.clone(), films(&from)?) } else { (from.parent().unwrap().to_path_buf(), vec![from]) };
    let have = run::engines(); let e = [plan::Engine::Nvidia, plan::Engine::Intel, plan::Engine::Vaapi].into_iter().find(|e| have.contains(e)).unwrap_or(plan::Engine::Cpu); let n = list.len(); let mut bad = 0; let mut made = std::collections::HashSet::new();
    for (i, f) in list.iter().enumerate() {
        let rel = f.strip_prefix(&base).unwrap(); let ext = if p.container == runemill::preset::Box_::Mp4 { "mp4" } else { "mkv" }; let mut t = to.clone(); for c in rel.parent().into_iter().flat_map(|d| d.components()) { let c = c.as_os_str().to_string_lossy(); t.push(if p.usb { plan::plain_name(&c) } else { c.into_owned() }); } let stem = f.file_stem().unwrap_or_default().to_string_lossy(); let stem = if p.usb { plan::plain_name(&stem) } else { stem.into_owned() }; let dir = t.clone(); t.push(format!("{stem}.{ext}")); let kind = f.extension().unwrap_or_default().to_string_lossy().to_lowercase(); let mut k = 1; while !made.insert(t.clone()) { t = dir.join(if k == 1 { format!("{stem} ({kind}).{ext}") } else { format!("{stem} ({kind} {k}).{ext}") }); k += 1; } println!("{} of {n}: {}", i + 1, rel.display()); if t.exists() { println!("  Already there, so it's skipped."); continue; }
        let r = (|| { let m = look(f)?; std::fs::create_dir_all(t.parent().unwrap()).map_err(|e| e.to_string())?; let part = t.with_file_name(format!(".runemill-{}.part", std::process::id())); let mut x = plan::plan(&m, &p, e)?; for w in x.words.iter().chain(&x.warnings) { println!("  {w}"); } let hold = Default::default(); let beat = |b: run::Beat| { use std::io::Write; print!("\r  {:.0}%  {:.1}x   ", b.done * 100., b.speed); std::io::stdout().flush().ok(); }; let mut r = run::convert(f, &part, &x, &m, None, &hold, beat); if r.is_err() && e != plan::Engine::Cpu { x = plan::plan(&m, &p, plan::Engine::Cpu)?; r = run::convert(f, &part, &x, &m, None, &hold, beat); } println!(); let r = r.and_then(|_| run::check(&part, &m, &x)).and_then(|_| std::fs::rename(&part, &t).map_err(|e| e.to_string())); if r.is_err() { std::fs::remove_file(&part).ok(); } r })(); if let Err(e) = r { bad += 1; println!("  Failed: {e}"); }
    } if bad > 0 { Err(format!("{bad} of {n} failed.")) } else { println!("Done."); Ok(()) }
}
fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    match a.first().map(|s| &**s) {
        Some("convert") => { if let Err(e) = by_hand(&a[1..]) { eprintln!("{e}"); std::process::exit(1); } return }
        Some("health") => { use std::io::{Read, Write}; let ok = std::net::TcpStream::connect_timeout(&SocketAddr::from(([127, 0, 0, 1], port())), std::time::Duration::from_secs(3)).and_then(|mut s| { s.set_read_timeout(Some(std::time::Duration::from_secs(3)))?; s.write_all(b"GET /api/health HTTP/1.0\r\n\r\n")?; let mut t = String::new(); s.read_to_string(&mut t)?; Ok(t.contains("200 OK")) }).unwrap_or(false); std::process::exit(!ok as i32) }
        Some(_) => { eprintln!("runemill              serve the page\nrunemill convert ...  convert without it\nrunemill health       is it answering?"); std::process::exit(2) } None => {}
    }
    let home = PathBuf::from(env("RUNEMILL_HOME").unwrap_or_else(|| "/config".into())); step_down(&home);
    let roots: Vec<PathBuf> = match env("RUNEMILL_FOLDERS") { Some(f) => f.split(':').filter(|s| !s.is_empty()).map(PathBuf::from).collect(), None => { let v: Vec<PathBuf> = ["/input", "/output", "/media", "/data"].iter().map(PathBuf::from).filter(|p| p.is_dir()).collect(); if v.is_empty() { eprintln!("RuneMill has no folders to work with. Mount some as /input and /output, or name them in RUNEMILL_FOLDERS."); } v } };
    let mill = Mill::open(home, roots); mill.start(); let key = env("RUNEMILL_PASSWORD").map(|p| Arc::new(web::key(&p, &web::salt(&mill)))); let (at, open) = (SocketAddr::from(([0, 0, 0, 0], port())), key.is_none()); let app = web::app(Web { mill: mill.clone(), key, gate: Default::default() });
    let rt = tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap();
    rt.block_on(async { let l = tokio::net::TcpListener::bind(at).await.unwrap_or_else(|e| { eprintln!("Port {} can't be used: {e}", at.port()); std::process::exit(1) }); println!("RuneMill {} is on port {}.{}", env!("CARGO_PKG_VERSION"), at.port(), if open { " There's no password, so keep it on a network you trust, or set RUNEMILL_PASSWORD." } else { "" });
        let end = async { #[cfg(unix)] { let mut t = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()).unwrap(); tokio::select! { _ = t.recv() => {}, _ = tokio::signal::ctrl_c() => {} } } #[cfg(not(unix))] { tokio::signal::ctrl_c().await.ok(); } }; tokio::select! { r = axum::serve(l, app) => { if let Err(e) = r { eprintln!("{e}"); } } _ = end => {} } });
    mill.close(); std::process::exit(0);
}
