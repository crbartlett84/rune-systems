//! The client against a real server. Set RUNEHEARTH_BIN to one to run it.
use hearth::api::{self, Fail, News, Server};
use serde_json::json;
use std::{process::{Child, Command}, sync::{Arc, atomic::{AtomicU64, Ordering::SeqCst}, mpsc}, time::Duration};
struct Kill(Child); impl Drop for Kill { fn drop(&mut self) { self.0.kill().ok(); self.0.wait().ok(); } }

#[test] fn whole_way() {
    let Ok(bin) = std::env::var("RUNEHEARTH_BIN") else { return eprintln!("RUNEHEARTH_BIN isn't set, so nothing was checked.") };
    let dir = std::env::temp_dir().join(format!("hearth-client-{}", std::process::id())); std::fs::create_dir_all(dir.join("home")).unwrap(); let port = 18000 + std::process::id() % 2000;
    assert!(matches!(api::find(&format!("127.0.0.1:{port}")), Err(Fail::Away(_))));
    let _s = Kill(Command::new(bin).env("RUNEHEARTH_HOME", dir.join("home")).env("PORT", port.to_string()).spawn().unwrap()); std::thread::sleep(Duration::from_secs(2));
    let (base, new) = api::find(&format!("127.0.0.1:{port}/")).unwrap(); assert_eq!((base.as_str(), new), (format!("http://127.0.0.1:{port}").as_str(), true));
    let nobody = Server::new(&base, ""); nobody.ask("POST", "start", Some(&json!({ "name": "Ann", "password": "longenough", "device": "t" }))).unwrap(); assert!(!api::find(&base).unwrap().1);
    assert!(matches!(Server::sign_in(&base, "ann", "wrong-one", "t"), Err(Fail::Said(_)))); let (ann, me) = Server::sign_in(&base, "ann", "longenough", "PC").unwrap(); assert_eq!(me["name"], "Ann");
    ann.ask("POST", "people", Some(&json!({ "name": "Bo", "color": "pink", "role": "adult", "password": "longenough" }))).unwrap(); let (bo, _) = Server::sign_in(&base, "bo", "longenough", "PC").unwrap();
    let (tx, rx) = mpsc::channel(); let now = Arc::new(AtomicU64::new(7)); api::listen(ann.clone(), 7, now.clone(), tx); assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), (7, News::Here));
    // A file goes up and comes back the same, twice, without landing on itself.
    let f = dir.join("a list & more.txt"); let body: Vec<u8> = (0..3_000_000u32).map(|i| (i * 7 % 251) as u8).collect(); std::fs::write(&f, &body).unwrap(); let id = bo.upload(&f).unwrap(); bo.ask("POST", "chats/1", Some(&json!({ "text": "héllo", "files": [id] }))).unwrap();
    let mut heard = vec![]; while let Ok((_, n)) = rx.recv_timeout(Duration::from_secs(2)) { heard.push(n); } assert!(heard.contains(&News::Chat(1))); assert!(heard.iter().any(|n| matches!(n, News::Note { title, text, to, .. } if title == "Bo in Home" && text == "héllo" && to == "chat-1")), "{heard:?}");
    let m = ann.get("chats/1").unwrap(); let got = &m["messages"][0]["files"][0]; assert_eq!(got["name"], "a list & more.txt"); let out = dir.join("out"); std::fs::create_dir_all(&out).unwrap(); let id = got["id"].as_str().unwrap();
    let (a, b) = (ann.save(id, "a list & more.txt", &out).unwrap(), ann.save(id, "../a list & more.txt", &out).unwrap()); assert_eq!(std::fs::read(&a).unwrap(), body); assert_ne!(a, b); assert_eq!(b.parent().unwrap(), out);
    ann.ask("POST", "sign-out", None).unwrap(); assert_eq!(ann.get("me").unwrap_err(), Fail::SignedOut); now.store(8, SeqCst); std::fs::remove_dir_all(&dir).ok();
}
