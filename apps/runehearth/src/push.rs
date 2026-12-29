//! Notifications on people's devices. Messages are locked so only the device can read them (RFC 8291), and signed
//! with this home's own key (RFC 8292). Nothing to register for, and no middleman beyond the browser's own service.
use crate::{home, store::*};
use base64ct::{Base64UrlUnpadded as B64, Encoding};
use jiff::ToSpan;
use ring::{aead, agreement, hkdf, rand::{SecureRandom, SystemRandom}, signature::{ECDSA_P256_SHA256_FIXED_SIGNING as ES256, EcdsaKeyPair, KeyPair}};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::json;
use std::{fs, path::Path, sync::{Arc, Mutex, mpsc}, time::Duration};

/// Something to tell someone.
#[derive(Clone, Debug)] pub struct Note { pub who: i64, pub title: String, pub text: String, /** Where tapping it goes. */ pub to: String, /** A newer one with the same tag replaces the old. */ pub tag: String }
pub struct Keys(EcdsaKeyPair);
impl Keys {
    pub fn open(home: &Path) -> Result<Keys, String> { let f = home.join("push.key"); let r = SystemRandom::new(); let b = match fs::read(&f) { Ok(b) => b, Err(_) => { let d = EcdsaKeyPair::generate_pkcs8(&ES256, &r).map_err(|e| e.to_string())?; fs::write(&f, d.as_ref()).map_err(|e| format!("Can't write to the data folder: {e}"))?; #[cfg(unix)] { use std::os::unix::fs::PermissionsExt; fs::set_permissions(&f, fs::Permissions::from_mode(0o600)).ok(); } d.as_ref().to_vec() } }; EcdsaKeyPair::from_pkcs8(&ES256, &b, &r).map(Keys).map_err(|e| format!("push.key is damaged: {e}")) }
    pub fn public(&self) -> String { B64::encode_string(self.0.public_key().as_ref()) }
    fn pass(&self, origin: &str, contact: &str) -> String { let t = format!("{}.{}", B64::encode_string(br#"{"typ":"JWT","alg":"ES256"}"#), B64::encode_string(json!({ "aud": origin, "exp": now() + 12 * 3600, "sub": contact }).to_string().as_bytes())); let s = self.0.sign(&SystemRandom::new(), t.as_bytes()).expect("signing"); format!("vapid t={t}.{}, k={}", B64::encode_string(s.as_ref()), self.public()) }
}
struct Len(usize); impl hkdf::KeyType for Len { fn len(&self) -> usize { self.0 } }
fn derive(salt: &[u8], ikm: &[u8], info: &[&[u8]], n: usize) -> Vec<u8> { let mut o = vec![0; n]; hkdf::Salt::new(hkdf::HKDF_SHA256, salt).extract(ikm).expand(info, Len(n)).and_then(|k| k.fill(&mut o)).expect("hkdf"); o }
pub fn lock(theirs: &[u8], auth: &[u8], text: &[u8]) -> Result<Vec<u8>, String> {
    let r = SystemRandom::new(); let bad = |_| "That device's key isn't right.".to_string(); let mine = agreement::EphemeralPrivateKey::generate(&agreement::ECDH_P256, &r).map_err(bad)?; let public = mine.compute_public_key().map_err(bad)?; let mut salt = [0u8; 16]; r.fill(&mut salt).map_err(bad)?;
    let (key, nonce) = agreement::agree_ephemeral(mine, &agreement::UnparsedPublicKey::new(&agreement::ECDH_P256, theirs), |s| { let k = derive(auth, s, &[b"WebPush: info\0", theirs, public.as_ref()], 32); (derive(&salt, &k, &[b"Content-Encoding: aes128gcm\0"], 16), derive(&salt, &k, &[b"Content-Encoding: nonce\0"], 12)) }).map_err(bad)?;
    let mut body = text.to_vec(); body.push(2); aead::LessSafeKey::new(aead::UnboundKey::new(&aead::AES_128_GCM, &key).map_err(bad)?).seal_in_place_append_tag(aead::Nonce::try_assume_unique_for_key(&nonce).map_err(bad)?, aead::Aad::empty(), &mut body).map_err(bad)?;
    let mut o = salt.to_vec(); o.extend(4096u32.to_be_bytes()); o.push(65); o.extend(public.as_ref()); o.extend(body); Ok(o)
}
/// Only the push services browsers use, so nobody can point this server at something else on the network.
pub fn fair(url: &str) -> bool { let Some(rest) = url.strip_prefix("https://") else { return false }; let host = rest.split(['/', '?', '#']).next().unwrap_or(""); if host.contains(['@', ':']) { return false; } let more = std::env::var("RUNEHEARTH_PUSH_HOSTS").unwrap_or_default(); ["fcm.googleapis.com", "push.services.mozilla.com", "push.apple.com", "notify.windows.com"].into_iter().chain(more.split(',').map(str::trim).filter(|h| !h.is_empty())).any(|h| host == h || host.strip_suffix(h).is_some_and(|r| r.ends_with('.'))) }
pub fn add(c: &Connection, who: i64, token: &str, url: &str, key: &str, auth: &str, contact: &str) -> R<()> { if !fair(url) || url.len() > 1000 { return Err("That isn't a push service this server knows.".into()); } if B64::decode_vec(key).map_or(true, |k| k.len() != 65) || B64::decode_vec(auth).map_or(true, |a| a.len() != 16) { return Err("That device's key isn't right.".into()); } c.execute("INSERT INTO pushes(person,session,url,key,auth,contact) VALUES(?,(SELECT id FROM sessions WHERE token=?),?,?,?,?) ON CONFLICT(url) DO UPDATE SET person=excluded.person,session=excluded.session,key=excluded.key,auth=excluded.auth,contact=excluded.contact", params![who, token, url, key, auth, contact]).map_err(oops)?; Ok(()) }

pub type Post = mpsc::Sender<Note>;
/// Sends notes from a thread of its own, so nobody waits for a push service.
pub fn start(db: Arc<Mutex<Connection>>, keys: Arc<Keys>) -> Post {
    let (tx, rx) = mpsc::channel::<Note>(); let web = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(20))).http_status_as_error(false).max_redirects(0).build().new_agent();
    std::thread::spawn(move || for n in rx { let to: Vec<(i64, String, String, String, String)> = db.lock().unwrap_or_else(|e| e.into_inner()).prepare("SELECT p.id,p.url,p.key,p.auth,p.contact FROM pushes p JOIN people q ON q.id=p.person JOIN sessions s ON s.id=p.session WHERE p.person=? AND q.active=1").and_then(|mut s| s.query_map([n.who], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)))?.collect()).unwrap_or_default();
        let cut = |s: &str, k: usize| if s.chars().count() > k { s.chars().take(k).collect::<String>() + "…" } else { s.into() }; let text = json!({ "title": cut(&n.title, 120), "body": cut(&n.text, 400), "to": n.to, "tag": n.tag }).to_string();
        for (id, url, key, auth, contact) in to { let r = (|| -> Result<u16, String> { let b = lock(&B64::decode_vec(&key).map_err(|e| e.to_string())?, &B64::decode_vec(&auth).map_err(|e| e.to_string())?, text.as_bytes())?; let origin = url.splitn(4, '/').take(3).collect::<Vec<_>>().join("/"); let r = web.post(&url).header("authorization", keys.pass(&origin, &contact)).header("content-encoding", "aes128gcm").header("content-type", "application/octet-stream").header("ttl", "86400").header("urgency", "high").send(&b[..]).map_err(|e| e.to_string())?; Ok(r.status().as_u16()) })();
            match r { Ok(404 | 410) => { db.lock().unwrap_or_else(|e| e.into_inner()).execute("DELETE FROM pushes WHERE id=?", [id]).ok(); } Ok(s) if s >= 400 => eprintln!("A push service refused a notification ({s})."), Err(e) => eprintln!("A notification couldn't be sent: {e}"), _ => {} } } }); tx
}
/// Looks every minute for what people should be reminded of: once in the morning, and shortly before anything with a time.
pub fn remind(c: &Connection, t: &jiff::Zoned) -> R<Vec<Note>> {
    let mut out = vec![]; let (day_, hour) = (t.date(), t.hour() as i64); let once = |k: &str| -> R<bool> { Ok(c.execute("INSERT OR IGNORE INTO told(key,at) VALUES(?,?)", params![k, now()]).map_err(oops)? > 0) }; c.execute("DELETE FROM told WHERE at<?", [now() - 5 * 86400]).map_err(oops)?;
    for p in people(c)?.into_iter().filter(|p| p.active) { let at: Option<i64> = c.query_row("SELECT remind FROM people WHERE id=? AND EXISTS(SELECT 1 FROM pushes WHERE person=people.id)", [p.id], |r| r.get(0)).optional().map_err(oops)?.flatten(); let d = home::due(c, &p)?; let mine: Vec<_> = d["due"].as_array().unwrap().iter().filter(|x| x["item"]["vals"]["who"].as_array().is_some_and(|w| w.iter().any(|i| i.as_i64() == Some(p.id)))).collect();
        if let Some(h) = at && hour >= h && hour < h + 3 { let v: Vec<_> = mine.iter().filter(|x| x["days"].as_i64().unwrap_or(9) <= 0).filter_map(|x| x["item"]["name"].as_str()).collect(); if !v.is_empty() && once(&format!("day-{}-{day_}", p.id))? { out.push(Note { who: p.id, title: if v.len() == 1 { "1 thing for you today".into() } else { format!("{} things for you today", v.len()) }, text: v.join(", "), to: "today".into(), tag: "day".into() }); } }
        for x in &mine { let Some(s) = x["due"].as_str().filter(|s| s.len() > 10) else { continue }; let Ok(w) = s.parse::<jiff::civil::DateTime>() else { continue }; let n = t.datetime(); let soon = n.checked_add(15.minutes()).unwrap_or(n); if w <= soon && w >= n.checked_sub(5.minutes()).unwrap_or(n) && once(&format!("item-{}-{}-{s}", p.id, x["item"]["id"]))? { out.push(Note { who: p.id, title: x["item"]["name"].as_str().unwrap_or("").into(), text: format!("At {}, on {}", w.strftime("%H:%M"), x["board"].as_str().unwrap_or("")), to: format!("item-{}", x["item"]["id"]), tag: format!("item-{}", x["item"]["id"]) }); } } } Ok(out)
}
#[cfg(test)] mod tests { use super::*; #[test] fn only_real_push_services() { for u in ["https://fcm.googleapis.com/fcm/send/x", "https://web.push.apple.com/x", "https://updates.push.services.mozilla.com/x"] { assert!(fair(u), "{u}"); } for u in ["http://fcm.googleapis.com/x", "https://evilpush.apple.com.example/x", "https://notpush.apple.com/x", "https://a@fcm.googleapis.com/x", "https://192.168.1.1/x", "https://fcm.googleapis.com:8080/x"] { assert!(!fair(u), "{u}"); } } }
