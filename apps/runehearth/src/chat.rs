//! The family chat, and private ones between people.
use crate::{push::Note, store::*};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde_json::{Value, json};

/// Nobody but the people in a private chat can read it, not even whoever runs the home. The home chat has everyone.
struct Chat { id: i64, name: String, members: Option<Vec<i64>> }
fn row(r: &Row) -> rusqlite::Result<Chat> { Ok(Chat { id: r.get(0)?, name: r.get(1)?, members: r.get::<_, Option<String>>(2)?.map(|s| serde_json::from_str(&s).unwrap_or_default()) }) }
fn mine(c: &Connection, me: &Person) -> R<Vec<Chat>> { let v: Vec<Chat> = c.prepare_cached("SELECT id,name,members FROM chats ORDER BY id").and_then(|mut s| s.query_map([], row)?.collect()).map_err(oops)?; Ok(v.into_iter().filter(|k| k.members.as_ref().is_none_or(|m| m.contains(&me.id))).collect()) }
fn one(c: &Connection, id: i64, me: &Person) -> R<Chat> { mine(c, me)?.into_iter().find(|k| k.id == id).ok_or("That chat isn't there.".into()) }
pub fn may_read(c: &Connection, id: i64, me: &Person) -> bool { one(c, id, me).is_ok() }
fn message(r: &Row) -> rusqlite::Result<Value> { Ok(json!({ "id": r.get::<_, i64>(0)?, "person": r.get::<_, i64>(1)?, "at": r.get::<_, i64>(2)?, "text": r.get::<_, Option<String>>(3)?, "item": r.get::<_, Option<i64>>(4)?, "item_name": r.get::<_, Option<String>>(5)? })) }
const MSG: &str = "SELECT m.id,m.person,m.at,m.text,m.item,(SELECT name FROM items i WHERE i.id=m.item) FROM messages m ";
/// Hides the name of something on a board this person can't see.
fn veil(c: &Connection, me: &Person, mut m: Value) -> Value { if let Some(i) = m["item"].as_i64() && item(c, i, me).is_err() { m["item"] = Value::Null; m["item_name"] = Value::Null; } m }
pub fn list(c: &Connection, me: &Person) -> R<Vec<Value>> {
    let mut out = vec![]; for k in mine(c, me)? { let last = c.query_row(&format!("{MSG} WHERE m.chat=? ORDER BY m.id DESC LIMIT 1"), [k.id], message).optional().map_err(oops)?; let read: i64 = c.query_row("SELECT last FROM reads WHERE chat=? AND person=?", params![k.id, me.id], |r| r.get(0)).optional().map_err(oops)?.unwrap_or(0); let n: i64 = c.query_row("SELECT COUNT(*) FROM messages WHERE chat=? AND id>? AND person<>? AND text IS NOT NULL", params![k.id, read, me.id], |r| r.get(0)).map_err(oops)?; out.push(json!({ "id": k.id, "name": k.name, "home": k.members.is_none(), "people": k.members, "unread": n, "read": read, "last": last.map(|m| veil(c, me, m)) })); }
    out.sort_by_key(|k| (!k["home"].as_bool().unwrap(), -k["last"]["id"].as_i64().unwrap_or(0))); Ok(out)
}
pub fn unread(c: &Connection, me: &Person) -> R<i64> { Ok(list(c, me)?.iter().map(|k| k["unread"].as_i64().unwrap_or(0)).sum()) }
pub fn make(c: &Connection, me: &Person, v: &Value) -> R<i64> {
    let all = people(c)?; let mut m: Vec<i64> = v["people"].as_array().map(|a| a.iter().filter_map(|x| x.as_i64()).filter(|i| all.iter().any(|p| p.id == *i && p.active)).collect()).unwrap_or_default(); m.push(me.id); m.sort(); m.dedup(); if m.len() < 2 { return Err("Pick someone to chat with.".into()); } let name: String = v["name"].as_str().unwrap_or("").trim().chars().take(60).collect();
    if name.is_empty() && let Some(k) = mine(c, me)?.into_iter().find(|k| k.name.is_empty() && k.members.as_ref() == Some(&m)) { return Ok(k.id); } c.execute("INSERT INTO chats(name,members) VALUES(?,?)", params![name, serde_json::to_string(&m).unwrap()]).map_err(oops)?; Ok(c.last_insert_rowid())
}
pub fn messages(c: &Connection, me: &Person, id: i64, before: i64) -> R<Value> { one(c, id, me)?; let mut v: Vec<Value> = c.prepare_cached(&format!("{MSG} WHERE m.chat=? AND m.id<? ORDER BY m.id DESC LIMIT 60")).and_then(|mut s| s.query_map(params![id, before], message)?.collect()).map_err(oops)?; v.reverse(); let seen: Vec<(i64, i64)> = c.prepare_cached("SELECT person,last FROM reads WHERE chat=?").and_then(|mut s| s.query_map([id], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).map_err(oops)?; Ok(json!({ "messages": v.into_iter().map(|m| veil(c, me, m)).collect::<Vec<_>>(), "read": seen })) }
pub fn say(c: &Connection, me: &Person, id: i64, v: &Value) -> R<(i64, Vec<Note>)> {
    let k = one(c, id, me)?; let t = v["text"].as_str().unwrap_or("").trim(); let about = v["item"].as_i64().map(|i| item(c, i, me)).transpose()?.map(|x| x.0); if t.is_empty() && about.is_none() || t.chars().count() > 5000 { return Err("Write something first, up to 5,000 letters.".into()); }
    c.execute("INSERT INTO messages(chat,person,at,text,item) VALUES(?,?,?,?,?)", params![id, me.id, now(), t, about.as_ref().map(|i| i.id)]).map_err(oops)?; let n = c.last_insert_rowid(); read(c, me, id, n)?;
    let title = if k.members.as_ref().is_some_and(|m| m.len() == 2) { me.name.clone() } else { format!("{} in {}", me.name, if k.members.is_none() { "Home" } else if k.name.is_empty() { "your chat" } else { &k.name }) }; let mut notes = vec![];
    for p in people(c)?.into_iter().filter(|p| p.active && p.id != me.id && k.members.as_ref().is_none_or(|m| m.contains(&p.id))) { let text = match &about { Some(i) if item(c, i.id, &p).is_ok() => format!("{t}{}{}", if t.is_empty() { "" } else { " · " }, i.name), _ if t.is_empty() => "Shared something".into(), _ => t.into() }; notes.push(Note { who: p.id, title: title.clone(), text: text.replace(" · ", ": "), to: format!("chat-{id}"), tag: format!("chat-{id}") }); } Ok((n, notes))
}
pub fn read(c: &Connection, me: &Person, id: i64, to: i64) -> R<()> { one(c, id, me)?; let top: i64 = c.query_row("SELECT COALESCE(MAX(id),0) FROM messages WHERE chat=?", [id], |r| r.get(0)).map_err(oops)?; c.execute("INSERT INTO reads(chat,person,last) VALUES(?,?,?) ON CONFLICT(chat,person) DO UPDATE SET last=MAX(last,excluded.last)", params![id, me.id, to.min(top)]).map_err(oops)?; Ok(()) }
/// Takes back your own message. People see that something was there.
pub fn take_back(c: &Connection, me: &Person, id: i64) -> R<i64> { let r: Option<i64> = c.query_row("SELECT chat FROM messages WHERE id=? AND person=?", [id, me.id], |r| r.get(0)).optional().map_err(oops)?; let k = r.ok_or("Only whoever wrote that can take it back.")?; one(c, k, me)?; c.execute("UPDATE messages SET text=NULL,item=NULL WHERE id=?", [id]).map_err(oops)?; Ok(k) }
/// Who else should hear about a change to something: people just given it, or who have it when someone comments.
pub fn about(c: &Connection, me: &Person, i: &Item, was: &[i64], comment: Option<&str>) -> R<Vec<Note>> { let mut v = vec![]; let has: Vec<i64> = i.vals.get("who").and_then(|w| w.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect()).unwrap_or_default(); for p in people(c)?.into_iter().filter(|p| p.active && p.id != me.id && has.contains(&p.id)) { if item(c, i.id, &p).is_err() { continue; } let (title, text) = match comment { Some(t) => (format!("{} on {}", me.name, i.name), t.to_string()), None if !was.contains(&p.id) => (format!("{} gave you something to do", me.name), i.name.clone()), _ => continue }; v.push(Note { who: p.id, title, text, to: format!("item-{}", i.id), tag: format!("item-{}", i.id) }); } Ok(v) }
