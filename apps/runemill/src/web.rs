//! The page and what it talks to. Addresses are relative, so it works under any path behind a proxy.
use crate::{mill::*, preset::Preset};
use axum::{Json, Router, body::Body, extract::{Path as Slot, Query, Request, State as With}, http::{HeaderMap, StatusCode, header}, middleware::{self, Next}, response::{IntoResponse, Response}, routing::{get, post}};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{path::PathBuf, sync::Arc, time::Duration};
use tokio::io::{AsyncReadExt, AsyncSeekExt};

#[derive(Clone)]
pub struct Web { pub mill: Arc<Mill>, /** Proof of the password, kept in a cookie. */ pub key: Option<Arc<String>>, pub gate: Arc<tokio::sync::Mutex<()>> }
type Out = Result<Json<Value>, (StatusCode, Json<Value>)>;
fn no(e: impl ToString) -> (StatusCode, Json<Value>) { (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))) }
fn yes() -> Out { Ok(Json(json!({ "ok": true }))) }
pub fn key(password: &str, salt: &str) -> String { Sha256::digest(format!("runemill|{salt}|{password}").as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }
fn same(a: &str, b: &str) -> bool { a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |x, (a, b)| x | (a ^ b)) == 0 }
fn signed_in(w: &Web, h: &HeaderMap) -> bool { let Some(k) = &w.key else { return true }; h.get_all(header::COOKIE).iter().filter_map(|c| c.to_str().ok()).flat_map(|c| c.split(';')).filter_map(|c| c.trim().strip_prefix("runemill=")).any(|c| same(c, k)) }

/// Heavy work (disks, ffprobe) stays off the threads that answer requests.
async fn away<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> T { tokio::task::spawn_blocking(f).await.expect("worker") }
async fn guard(With(w): With<Web>, r: Request, next: Next) -> Response {
    let p = r.uri().path().to_string(); let api = p.starts_with("/api/");
    // Another site can make a browser send a form here, but not with this header.
    if r.method() != "GET" && r.method() != "HEAD" && !r.headers().contains_key("x-rune") { return (StatusCode::FORBIDDEN, Json(json!({ "error": "Refused." }))).into_response(); }
    if api && !matches!(&*p, "/api/sign-in" | "/api/health") && !signed_in(&w, r.headers()) { return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "Sign in first." }))).into_response(); }
    let mut o = next.run(r).await; let h = o.headers_mut(); for (k, v) in [("x-content-type-options", "nosniff"), ("referrer-policy", "same-origin"), ("content-security-policy", "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'self'")] { h.insert(k, v.parse().unwrap()); } if api { h.entry("cache-control").or_insert("no-store".parse().unwrap()); } o
}
#[derive(Deserialize)] struct Pass { password: String }
#[derive(Deserialize)] struct At { path: Option<PathBuf> }
#[derive(Deserialize)] struct Add { paths: Vec<PathBuf>, output: PathBuf, preset: String }
#[derive(Deserialize)] struct Look { path: PathBuf, preset: Preset }
#[derive(Deserialize)] struct On { on: bool }

pub fn app(w: Web) -> Router {
    let file = |t: &'static str, b: &'static [u8]| move || async move { ([(header::CONTENT_TYPE, t), (header::CACHE_CONTROL, "no-cache")], b) };
    Router::new()
        .route("/", get(file("text/html; charset=utf-8", include_bytes!("../web/index.html")))).route("/app.css", get(file("text/css; charset=utf-8", include_bytes!("../web/app.css")))).route("/app.js", get(file("text/javascript; charset=utf-8", include_bytes!("../web/app.js")))).route("/icon.png", get(file("image/png", include_bytes!("../web/icon.png")))).route("/manifest.json", get(file("application/manifest+json", include_bytes!("../web/manifest.json"))))
        .route("/api/health", get(|| async { "ok" }))
        .route("/api/sign-in", post(|With(w): With<Web>, Json(p): Json<Pass>| async move { let Some(k) = w.key.clone() else { return yes().into_response() }; // One guess at a time, and a wrong one costs a second.
            let _g = w.gate.lock().await; let salt = salt(&w.mill); if !same(&key(&p.password, &salt), &k) { tokio::time::sleep(Duration::from_secs(1)).await; return (StatusCode::UNAUTHORIZED, Json(json!({ "error": "That isn't the password." }))).into_response(); } ([(header::SET_COOKIE, format!("runemill={k}; HttpOnly; SameSite=Strict; Max-Age=31536000"))], Json(json!({ "ok": true }))).into_response() }))
        .route("/api/sign-out", post(|| async { ([(header::SET_COOKIE, "runemill=; HttpOnly; SameSite=Strict; Max-Age=0")], Json(json!({ "ok": true }))) }))
        .route("/api/state", get(|With(w): With<Web>| async move { let locked = w.key.is_some(); Json(away(move || { let mut v = w.mill.view(); v["locked"] = locked.into(); v }).await) }))
        .route("/api/browse", get(|With(w): With<Web>, Query(q): Query<At>| async move { away(move || w.mill.browse(q.path.as_deref())).await.map(Json).map_err(no) }))
        .route("/api/add", post(|With(w): With<Web>, Json(a): Json<Add>| async move { away(move || w.mill.add(&a.paths, &a.output, &a.preset)).await.map(|n| Json(json!({ "added": n }))).map_err(no) }))
        .route("/api/explain", post(|With(w): With<Web>, Json(a): Json<Look>| async move { away(move || { let mut p = a.preset; p.check()?; w.mill.explain(&a.path, &p) }).await.map(Json).map_err(no) }))
        .route("/api/try", post(|With(w): With<Web>, Json(a): Json<Look>| async move { away(move || { let mut p = a.preset; p.check()?; w.mill.try_it(&a.path, p) }).await.map(|id| Json(json!({ "id": id }))).map_err(no) }))
        .route("/api/try/{id}", get(|With(w): With<Web>, Slot(id): Slot<u64>| async move { w.mill.tried(id).map(|t| Json(json!(t))).ok_or_else(|| no("That try is gone.")) }))
        .route("/api/try/{id}/video", get(|With(w): With<Web>, Slot(id): Slot<u64>, h: HeaderMap| async move { match w.mill.tried(id) { Some(t) if t.ready => film(t.file, &h).await, _ => StatusCode::NOT_FOUND.into_response() } }))
        .route("/api/job/{id}/{what}", post(|With(w): With<Web>, Slot((id, what)): Slot<(u64, String)>| async move { away(move || w.mill.job(id, &what)).await.map_err(no)?; yes() }))
        .route("/api/clear/{what}", post(|With(w): With<Web>, Slot(what): Slot<String>| async move { w.mill.clear(&what); yes() }))
        .route("/api/pause", post(|With(w): With<Web>, Json(o): Json<On>| async move { w.mill.pause(o.on); yes() }))
        .route("/api/settings", post(|With(w): With<Web>, Json(s): Json<Settings>| async move { w.mill.set(s); yes() }))
        .route("/api/preset", post(|With(w): With<Web>, Json(p): Json<Preset>| async move { w.mill.put_preset(p).map(|id| Json(json!({ "id": id }))).map_err(no) }))
        .route("/api/preset/{id}/remove", post(|With(w): With<Web>, Slot(id): Slot<String>| async move { w.mill.drop_preset(&id).map_err(no)?; yes() }))
        .route("/api/line", post(|With(w): With<Web>, Json(l): Json<Line>| async move { away(move || w.mill.put_line(l)).await.map(|id| Json(json!({ "id": id }))).map_err(no) }))
        .route("/api/line/{id}/{what}", post(|With(w): With<Web>, Slot((id, what)): Slot<(String, String)>| async move { match &*what { "remove" => w.mill.drop_line(&id), "redo" => w.mill.redo(&id), _ => return Err(no("Unknown.")) } yes() }))
        .layer(middleware::from_fn_with_state(w.clone(), guard)).with_state(w)
}
pub fn salt(m: &Mill) -> String { let f = m.home.join("salt"); std::fs::read_to_string(&f).unwrap_or_else(|_| { let s = fresh() + &fresh(); std::fs::write(&f, &s).ok(); s }) }
/// A video, in the pieces a browser asks for.
async fn film(p: PathBuf, h: &HeaderMap) -> Response {
    let Ok(mut f) = tokio::fs::File::open(&p).await else { return StatusCode::NOT_FOUND.into_response() }; let n = f.metadata().await.map_or(0, |m| m.len()); let r = h.get(header::RANGE).and_then(|r| r.to_str().ok()).and_then(|r| r.strip_prefix("bytes=")).and_then(|r| { let (a, b) = r.split_once('-')?; Some(match (a.parse::<u64>(), b.parse::<u64>()) { (Ok(a), Ok(b)) => (a, b.min(n.saturating_sub(1))), (Ok(a), _) => (a, n.saturating_sub(1)), (_, Ok(b)) => (n.saturating_sub(b), n.saturating_sub(1)), _ => return None }) }); let (a, b) = r.unwrap_or((0, n.saturating_sub(1)));
    if a > b || a >= n { return (StatusCode::RANGE_NOT_SATISFIABLE, [(header::CONTENT_RANGE, format!("bytes */{n}"))]).into_response(); } let b = b.min(a + (8 << 20) - 1).max(a); let mut v = vec![0; (b - a + 1) as usize]; if f.seek(std::io::SeekFrom::Start(a)).await.is_err() || f.read_exact(&mut v).await.is_err() { return StatusCode::INTERNAL_SERVER_ERROR.into_response(); }
    let whole = r.is_none() && b + 1 == n; let mut o = Response::builder().status(if whole { 200 } else { 206 }).header(header::CONTENT_TYPE, "video/mp4").header(header::ACCEPT_RANGES, "bytes"); if !whole { o = o.header(header::CONTENT_RANGE, format!("bytes {a}-{b}/{n}")); } o.body(Body::from(v)).unwrap()
}
