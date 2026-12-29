//! Photos and files: on things, in chat and on recipes. Each is kept in the data folder under a name nobody can guess,
//! and only given to people who can see what it's attached to.
use crate::{chat, store::*};
use image::{DynamicImage, ImageDecoder, ImageReader, codecs::jpeg::JpegEncoder};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};
use std::{fs, io::{BufWriter, Read}, path::{Path, PathBuf}, sync::Mutex, time::{Duration, SystemTime}};

pub fn folder(home: &Path) -> PathBuf { home.join("files") }
pub fn small_of(p: &Path) -> PathBuf { p.with_extension("small") }
/// What a file really is, going by how it starts. What the sender calls it doesn't count.
pub fn kind(b: &[u8]) -> &'static str {
    let at = |n: usize, s: &[u8]| b.get(n..n + s.len()) == Some(s); let brand = b.get(8..12).unwrap_or(b"");
    if at(0, b"\xFF\xD8\xFF") { "image/jpeg" } else if at(0, b"\x89PNG\r\n\x1a\n") { "image/png" } else if at(0, b"GIF87a") || at(0, b"GIF89a") { "image/gif" } else if at(0, b"RIFF") && at(8, b"WEBP") { "image/webp" } else if at(0, b"RIFF") && at(8, b"WAVE") { "audio/wav" } else if at(0, b"%PDF-") { "application/pdf" }
    else if at(4, b"ftyp") { match brand { b"heic" | b"heix" | b"hevc" | b"heim" | b"heis" | b"mif1" | b"msf1" => "image/heic", b"avif" | b"avis" => "image/avif", b"qt  " => "video/quicktime", b"M4A " | b"M4B " => "audio/mp4", _ => "video/mp4" } }
    else if at(0, b"\x1A\x45\xDF\xA3") { "video/webm" } else if at(0, b"OggS") { "audio/ogg" } else if at(0, b"ID3") || at(0, b"\xFF\xFB") || at(0, b"\xFF\xF3") || at(0, b"\xFF\xF2") { "audio/mpeg" } else { "application/octet-stream" }
}
/// Safe to show in the page. Anything else is only ever downloaded, so a file can't run as if it were part of RuneHearth.
pub fn shows(k: &str) -> bool { matches!(k, "image/jpeg" | "image/png" | "image/gif" | "image/webp" | "image/avif" | "application/pdf") || k.starts_with("video/") || k.starts_with("audio/") }
/// Makes the small picture used in lists, and says how big the real one is.
pub fn shrink(from: &Path, to: &Path) -> Option<(u32, u32)> {
    let _one = one_at_a_time(); let mut i = open(from)?.0; let size = (i.width(), i.height()); if i.width().max(i.height()) > 720 { i = i.thumbnail(720, 720); } save(i, to, 82)?; Some(size)
}
/// A big photo takes a lot of memory while it's open.
fn one_at_a_time() -> std::sync::MutexGuard<'static, ()> { static ONE: Mutex<()> = Mutex::new(()); ONE.lock().unwrap_or_else(|e| e.into_inner()) }
/// Opens a picture the right way up, and says whether it had to be turned.
fn open(from: &Path) -> Option<(DynamicImage, bool)> { let mut d = ImageReader::open(from).ok()?.with_guessed_format().ok()?.into_decoder().ok()?; let (w, h) = d.dimensions(); if w as u64 * h as u64 > 60_000_000 { return None; } let turn = d.orientation().ok()?; let mut i = DynamicImage::from_decoder(d).ok()?; i.apply_orientation(turn); Some((i, turn != image::metadata::Orientation::NoTransforms)) }
fn save(i: DynamicImage, to: &Path, quality: u8) -> Option<()> {
    // See-through parts become white, as they would on paper.
    let rgb = if i.color().has_alpha() { let a = i.to_rgba8(); let mut o = image::RgbImage::new(a.width(), a.height()); for (p, q) in a.pixels().zip(o.pixels_mut()) { let k = p[3] as u32; for n in 0..3 { q[n] = ((p[n] as u32 * k + 255 * (255 - k)) / 255) as u8; } } o } else { i.to_rgb8() };
    let mut f = BufWriter::new(fs::File::create(to).ok()?); JpegEncoder::new_with_quality(&mut f, quality).encode_image(&rgb).ok()
}
/// Keeps a copy that's big enough for a screen on the wall, instead of the whole photo.
pub fn screen(p: &Path) { let small = { let _one = one_at_a_time(); let Some((i, _)) = open(p) else { return }; if i.width().max(i.height()) <= 2560 { return; } let t = p.with_extension("part"); save(i.resize(2560, 2560, image::imageops::FilterType::Triangle), &t, 87).is_some() && fs::rename(&t, p).is_ok() }; if small { shrink(p, &small_of(p)); } }
/// Looks at what arrived: what it is, and its size if it's a picture.
pub fn look(p: &Path) -> (&'static str, Option<(u32, u32)>) { let mut b = vec![]; fs::File::open(p).and_then(|f| f.take(64).read_to_end(&mut b)).ok(); let k = kind(&b); let size = if matches!(k, "image/jpeg" | "image/png" | "image/gif" | "image/webp") { shrink(p, &small_of(p)) } else { None }; (k, size) }

const COLS: &str = "id,name,kind,size,width,height,person,at";
fn row(r: &Row) -> rusqlite::Result<Value> { let k: String = r.get(2)?; Ok(json!({ "id": r.get::<_, String>(0)?, "name": r.get::<_, String>(1)?, "shows": shows(&k), "kind": k, "size": r.get::<_, i64>(3)?, "width": r.get::<_, Option<u32>>(4)?, "height": r.get::<_, Option<u32>>(5)?, "person": r.get::<_, i64>(6)?, "at": r.get::<_, i64>(7)? })) }
pub fn one(c: &Connection, id: &str) -> R<Value> { c.query_row(&format!("SELECT {COLS} FROM files WHERE id=? AND trashed IS NULL"), [id], row).optional().map_err(oops)?.ok_or("That file isn't there any more.".into()) }
/// `on` is item, message or recipe.
pub fn of(c: &Connection, on: &str, id: i64) -> R<Vec<Value>> { c.prepare_cached(&format!("SELECT {COLS} FROM files WHERE {on}=? AND trashed IS NULL ORDER BY pos,at,rowid")).and_then(|mut s| s.query_map([id], row)?.collect()).map_err(oops) }
pub fn add(c: &Connection, me: &Person, id: &str, name: &str, k: &str, size: u64, wh: Option<(u32, u32)>) -> R<()> { let n: String = name.rsplit(['/', '\\']).next().unwrap_or("").chars().filter(|x| !x.is_control()).take(120).collect(); let n = if n.trim().is_empty() { if k.starts_with("image/") { "Photo".into() } else { "File".into() } } else { n.trim().to_string() }; c.execute("INSERT INTO files(id,name,kind,size,width,height,person,at) VALUES(?,?,?,?,?,?,?,?)", params![id, n, k, size as i64, wh.map(|w| w.0), wh.map(|w| w.1), me.id, now()]).map_err(oops)?; Ok(()) }
/// Puts files this person has just sent where they belong. A file can only be put somewhere once.
pub fn attach(c: &Connection, me: &Person, ids: &[String], on: &str, to: i64) -> R<()> { if ids.len() > 20 { return Err("That's more than 20 files at once.".into()); } for (n, i) in ids.iter().enumerate() { if c.execute(&format!("UPDATE files SET {on}=?,pos=? WHERE id=? AND person=? AND item IS NULL AND message IS NULL AND recipe IS NULL AND frame=0 AND trashed IS NULL"), params![to, n as i64, i, me.id]).map_err(oops)? == 0 { return Err("One of those files isn't there any more. Add it again.".into()); } } Ok(()) }
pub fn ids(v: &Value) -> Vec<String> { v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(String::from)).collect()).unwrap_or_default() }
/// What a file is called and what it is, if this person may have it.
pub fn may(c: &Connection, id: &str, me: &Person) -> R<(String, String)> {
    let gone = || "That file isn't there any more.".to_string(); let r: Option<(String, String, Option<i64>, Option<i64>, bool, i64)> = c.query_row("SELECT name,kind,item,message,recipe IS NOT NULL OR frame=1,person FROM files WHERE id=? AND trashed IS NULL", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?))).optional().map_err(oops)?; let (n, k, i, m, all, p) = r.ok_or_else(gone)?;
    let ok = if let Some(i) = i { item(c, i, me).is_ok() } else if let Some(m) = m { c.query_row("SELECT chat FROM messages WHERE id=?", [m], |r| r.get(0)).is_ok_and(|k: i64| chat::may_read(c, k, me)) } else { all || p == me.id && p > 0 }; if ok { Ok((n, k)) } else { Err(gone()) }
}
/// Takes a file off a thing, or puts it back. Gives the board and the thing.
pub fn bin(c: &Connection, me: &Person, id: &str, on: bool) -> R<(i64, i64)> { a_person(me)?; let r: Option<(Option<i64>, i64, String, bool)> = c.query_row("SELECT item,person,name,frame FROM files WHERE id=? AND (trashed IS NULL)=?", params![id, on], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional().map_err(oops)?; if let Some((None, _, _, true)) = r { can_edit(me)?; c.execute("UPDATE files SET trashed=? WHERE id=?", params![on.then(now), id]).map_err(oops)?; return Ok((0, 0)); } let Some((Some(i), p, n, _)) = r else { return Err("That file isn't there any more.".into()) }; let (i, _) = item(c, i, me)?; if p != me.id { can_edit(me)?; } c.execute("UPDATE files SET trashed=? WHERE id=?", params![on.then(now), id]).map_err(oops)?; log_file(c, me, &i, &format!("{} {n}", if on { "took off" } else { "put back" }))?; Ok((i.board, i.id)) }
pub fn burn(home: &Path, id: &str) { let p = folder(home).join(id); fs::remove_file(small_of(&p)).ok(); fs::remove_file(p).ok(); }
/// Clears out what nobody needs: sent but never used, binned a month ago, or left behind by something deleted.
pub fn sweep(c: &Connection, home: &Path) {
    let old: Vec<String> = c.prepare("SELECT id FROM files WHERE trashed<? OR (item IS NULL AND message IS NULL AND recipe IS NULL AND frame=0 AND at<?)").and_then(|mut s| s.query_map([now() - 30 * 86400, now() - 86400], |r| r.get(0))?.collect()).unwrap_or_default(); for i in old { if c.execute("DELETE FROM files WHERE id=?", [&i]).is_ok() { burn(home, &i); } }
    let day = SystemTime::now() - Duration::from_secs(86400); for e in fs::read_dir(folder(home)).into_iter().flatten().flatten() { let n = e.file_name().to_string_lossy().into_owned(); let id = n.split('.').next().unwrap_or(""); if e.metadata().and_then(|m| m.modified()).is_ok_and(|t| t < day) && !c.query_row("SELECT EXISTS(SELECT 1 FROM files WHERE id=?)", [id], |r| r.get(0)).unwrap_or(true) { fs::remove_file(e.path()).ok(); } }
}
#[cfg(test)] mod tests { use super::*;
    #[test] fn goes_by_the_file_not_the_name() { assert_eq!(kind(b"\xFF\xD8\xFF\xE0...."), "image/jpeg"); assert_eq!(kind(b"<html><script>"), "application/octet-stream"); assert_eq!(kind(b"<svg xmlns="), "application/octet-stream"); assert_eq!(kind(b"\0\0\0\x18ftypheic"), "image/heic"); assert_eq!(kind(b""), "application/octet-stream"); assert!(!shows("application/octet-stream") && !shows("image/svg+xml") && !shows("text/html") && !shows("image/heic")); }
    #[test] fn small_pictures_are_the_right_way_up() { let d = std::env::temp_dir().join(fresh(6)); fs::create_dir(&d).unwrap(); let p = d.join("a"); let mut i = image::RgbaImage::new(1600, 800); for q in i.pixels_mut() { *q = image::Rgba([0, 0, 0, 0]); } i.save_with_format(&p, image::ImageFormat::Png).unwrap(); assert_eq!(look(&p), ("image/png", Some((1600, 800)))); let t = ImageReader::open(small_of(&p)).unwrap().with_guessed_format().unwrap().decode().unwrap(); assert_eq!((t.width(), t.height()), (720, 360)); assert!(t.to_rgb8().get_pixel(5, 5)[0] > 250); fs::write(&p, b"\x89PNG\r\n\x1a\nnot really").unwrap(); assert_eq!(look(&p), ("image/png", None)); fs::remove_dir_all(d).unwrap(); }
}
