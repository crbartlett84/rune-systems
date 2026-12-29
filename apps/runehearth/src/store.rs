//! What a home is made of, and keeping it safe on disk.
use crate::turn::Repeat;
use argon2::{Argon2, PasswordHash, PasswordHasher, PasswordVerifier, password_hash::SaltString};
use jiff::{Zoned, civil::{Date, DateTime}};
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use std::path::Path;

pub type Vals = Map<String, Value>;
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Role { /** Runs the home: people, and everything else. */ Admin, Adult, /** Ticks things off and comments. */ Kid, /** Not a person: a tablet on the wall that everyone uses. */ Screen }
/// A grown-up, signed in as themselves.
pub fn grown(p: &Person) -> bool { matches!(p.role, Role::Admin | Role::Adult) }
#[derive(Clone, Debug, Serialize)] pub struct Person { pub id: i64, pub name: String, pub color: String, pub role: Role, pub active: bool }
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")]
pub enum Kind { Status, People, Date, Text, Number, Money, Check, Link, Choice }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct Choice { pub id: String, pub name: String, pub color: String, /** Picking this finishes the thing. */ #[serde(default)] pub done: bool }
/// The columns called who, due and status are the ones the Today page and the calendar understand.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct Column { pub id: String, pub name: String, pub kind: Kind, #[serde(default)] pub options: Vec<Choice>, /** For dates: say so this many days before. */ #[serde(default)] pub remind: Option<u32> }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct Group { pub id: String, pub name: String, pub color: String }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum Share { Everyone, Adults, Only(Vec<i64>) }
/// When something is finished ("done") or gets a status, move it to a group.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct Rule { pub when: String, pub to: String }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Board { #[serde(default)] pub id: i64, pub name: String, #[serde(default)] pub about: String, #[serde(default = "volt")] pub color: String, #[serde(default = "all")] pub share: Share, #[serde(default)] pub columns: Vec<Column>, #[serde(default)] pub groups: Vec<Group>, #[serde(default)] pub rules: Vec<Rule>, #[serde(default)] pub pos: f64, #[serde(default)] pub archived: bool, #[serde(default)] pub owner: i64 }
fn volt() -> String { "volt".into() } fn all() -> Share { Share::Everyone }
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)] pub struct Step { pub id: String, pub text: String, #[serde(default)] pub done: bool }
#[derive(Clone, Debug, Serialize, Deserialize)] pub struct Item { pub id: i64, pub board: i64, pub group: String, pub name: String, pub vals: Vals, pub steps: Vec<Step>, pub repeat: Option<Repeat>, pub done: bool, pub done_at: Option<i64>, pub done_by: Option<i64>, pub pos: f64, pub created: i64, pub rev: i64, pub trashed: bool, #[serde(default)] pub comments: i64, #[serde(default)] pub last_done: Option<(i64, Option<i64>)>, #[serde(default)] pub files: i64, /** The first photo on it. */ #[serde(default)] pub cover: Option<String>, #[serde(default)] pub links: i64 }

pub const COLORS: [&str; 10] = ["volt", "ember", "green", "yellow", "red", "violet", "pink", "teal", "lime", "slate"];
const TABLES: &str = "
PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA synchronous=NORMAL;
CREATE TABLE IF NOT EXISTS people(id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE COLLATE NOCASE, color TEXT NOT NULL, role TEXT NOT NULL, hash TEXT, active INTEGER NOT NULL DEFAULT 1, calendar TEXT, remind INTEGER DEFAULT 8);
CREATE TABLE IF NOT EXISTS sessions(id INTEGER PRIMARY KEY, token TEXT NOT NULL UNIQUE, person INTEGER NOT NULL REFERENCES people(id), name TEXT NOT NULL, created INTEGER NOT NULL, seen INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS boards(id INTEGER PRIMARY KEY, body TEXT NOT NULL, pos REAL NOT NULL, archived INTEGER NOT NULL DEFAULT 0);
CREATE TABLE IF NOT EXISTS items(id INTEGER PRIMARY KEY, board INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE, grp TEXT NOT NULL, name TEXT NOT NULL, vals TEXT NOT NULL, steps TEXT NOT NULL, repeat TEXT, done_at INTEGER, done_by INTEGER, pos REAL NOT NULL, created INTEGER NOT NULL, rev INTEGER NOT NULL DEFAULT 1, trashed INTEGER);
CREATE INDEX IF NOT EXISTS items_board ON items(board, trashed, pos);
CREATE TABLE IF NOT EXISTS comments(id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, person INTEGER, at INTEGER NOT NULL, text TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS comments_item ON comments(item);
CREATE TABLE IF NOT EXISTS dones(id INTEGER PRIMARY KEY, item INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, person INTEGER, at INTEGER NOT NULL, due TEXT);
CREATE INDEX IF NOT EXISTS dones_item ON dones(item, at);
CREATE TABLE IF NOT EXISTS log(id INTEGER PRIMARY KEY, at INTEGER NOT NULL, person INTEGER, board INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE, item INTEGER, words TEXT NOT NULL, before TEXT, rev INTEGER, dones INTEGER, undone INTEGER NOT NULL DEFAULT 0);
CREATE INDEX IF NOT EXISTS log_board ON log(board, id); CREATE INDEX IF NOT EXISTS log_item ON log(item, id);
CREATE TABLE IF NOT EXISTS chats(id INTEGER PRIMARY KEY, name TEXT NOT NULL DEFAULT '', members TEXT);
INSERT INTO chats(id,name) SELECT 1,'Home' WHERE NOT EXISTS(SELECT 1 FROM chats);
CREATE TABLE IF NOT EXISTS messages(id INTEGER PRIMARY KEY AUTOINCREMENT, chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE, person INTEGER NOT NULL, at INTEGER NOT NULL, text TEXT, item INTEGER);
CREATE INDEX IF NOT EXISTS messages_chat ON messages(chat, id);
CREATE TABLE IF NOT EXISTS reads(chat INTEGER NOT NULL REFERENCES chats(id) ON DELETE CASCADE, person INTEGER NOT NULL, last INTEGER NOT NULL, PRIMARY KEY(chat, person));
CREATE TABLE IF NOT EXISTS pushes(id INTEGER PRIMARY KEY, person INTEGER NOT NULL REFERENCES people(id), session INTEGER REFERENCES sessions(id) ON DELETE CASCADE, url TEXT NOT NULL UNIQUE, key TEXT NOT NULL, auth TEXT NOT NULL, contact TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS calendars(id INTEGER PRIMARY KEY, owner INTEGER NOT NULL REFERENCES people(id), name TEXT NOT NULL, color TEXT NOT NULL, share TEXT NOT NULL, url TEXT NOT NULL, fetched INTEGER, problem TEXT);
CREATE TABLE IF NOT EXISTS events(calendar INTEGER NOT NULL REFERENCES calendars(id) ON DELETE CASCADE, title TEXT NOT NULL, place TEXT NOT NULL, all_day INTEGER NOT NULL, start TEXT NOT NULL, end TEXT NOT NULL);
CREATE INDEX IF NOT EXISTS events_when ON events(start);
CREATE TABLE IF NOT EXISTS told(key TEXT PRIMARY KEY, at INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS settings(key TEXT PRIMARY KEY, value TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS links(a INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, b INTEGER NOT NULL REFERENCES items(id) ON DELETE CASCADE, PRIMARY KEY(a, b));
CREATE INDEX IF NOT EXISTS links_b ON links(b);
CREATE TABLE IF NOT EXISTS recipes(id INTEGER PRIMARY KEY, name TEXT NOT NULL, serves INTEGER, minutes INTEGER, link TEXT, ingredients TEXT NOT NULL, method TEXT NOT NULL, person INTEGER, created INTEGER NOT NULL, trashed INTEGER);
CREATE TABLE IF NOT EXISTS meals(id INTEGER PRIMARY KEY, day TEXT NOT NULL, slot TEXT NOT NULL, name TEXT NOT NULL, recipe INTEGER REFERENCES recipes(id) ON DELETE SET NULL, cook INTEGER, serves INTEGER);
CREATE INDEX IF NOT EXISTS meals_day ON meals(day);
CREATE TABLE IF NOT EXISTS files(id TEXT PRIMARY KEY, name TEXT NOT NULL, kind TEXT NOT NULL, size INTEGER NOT NULL, width INTEGER, height INTEGER, person INTEGER NOT NULL, at INTEGER NOT NULL, item INTEGER REFERENCES items(id) ON DELETE CASCADE, message INTEGER REFERENCES messages(id) ON DELETE CASCADE, recipe INTEGER REFERENCES recipes(id) ON DELETE CASCADE, frame INTEGER NOT NULL DEFAULT 0, source TEXT, pos INTEGER NOT NULL DEFAULT 0, trashed INTEGER);
CREATE INDEX IF NOT EXISTS files_item ON files(item); CREATE INDEX IF NOT EXISTS files_message ON files(message); CREATE INDEX IF NOT EXISTS files_recipe ON files(recipe);
CREATE TABLE IF NOT EXISTS headsups(id INTEGER PRIMARY KEY, owner INTEGER NOT NULL REFERENCES people(id), calendar INTEGER REFERENCES calendars(id) ON DELETE CASCADE, words TEXT NOT NULL, name TEXT NOT NULL, board INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE, grp TEXT NOT NULL, who TEXT NOT NULL, lead INTEGER);
CREATE TABLE IF NOT EXISTS raised(rule INTEGER NOT NULL REFERENCES headsups(id) ON DELETE CASCADE, event TEXT NOT NULL, day TEXT NOT NULL, title TEXT NOT NULL, item INTEGER NOT NULL, rev INTEGER NOT NULL, PRIMARY KEY(rule, event));
CREATE TABLE IF NOT EXISTS watches(id INTEGER PRIMARY KEY, person INTEGER NOT NULL REFERENCES people(id), entity TEXT NOT NULL, label TEXT NOT NULL, how TEXT NOT NULL, value TEXT NOT NULL, mins INTEGER NOT NULL, name TEXT NOT NULL, board INTEGER NOT NULL REFERENCES boards(id) ON DELETE CASCADE, grp TEXT NOT NULL, who TEXT NOT NULL, armed INTEGER NOT NULL DEFAULT 0, since INTEGER, last INTEGER);
PRAGMA user_version=2;";
pub const TIMERS: &str = "CREATE TABLE IF NOT EXISTS timers(id INTEGER PRIMARY KEY AUTOINCREMENT, name TEXT NOT NULL, secs INTEGER NOT NULL, ends INTEGER, left INTEGER, person INTEGER NOT NULL, rang INTEGER);";
/// Adds what later versions need to a table that's already there.
fn column(c: &Connection, table: &str, name: &str, kind: &str) -> rusqlite::Result<()> { let there: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM pragma_table_info(?) WHERE name=?)", [table, name], |r| r.get(0))?; if !there { c.execute_batch(&format!("ALTER TABLE {table} ADD COLUMN {name} {kind}"))?; } Ok(()) }
pub type R<T> = Result<T, String>;
pub fn oops(e: rusqlite::Error) -> String { eprintln!("Database: {e}"); if e.to_string().contains("readonly") || e.to_string().contains("disk") { "RuneHearth can't write to its data folder.".into() } else { "Something went wrong saving that.".into() } }
pub fn now() -> i64 { jiff::Timestamp::now().as_second() }
pub fn today() -> Date { Zoned::now().date() }
pub fn fresh(n: usize) -> String { let mut b = vec![0u8; n]; getrandom::fill(&mut b).expect("random numbers"); b.iter().map(|x| format!("{x:02x}")).collect() }
pub fn digest(t: &str) -> String { Sha256::digest(t.as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }
pub fn open(p: &Path) -> rusqlite::Result<Connection> { let c = Connection::open(p)?; c.busy_timeout(std::time::Duration::from_secs(5))?; c.execute_batch(TABLES)?; c.execute_batch(TIMERS)?; column(&c, "sessions", "screen", "INTEGER NOT NULL DEFAULT 0")?; column(&c, "events", "uid", "TEXT NOT NULL DEFAULT ''")?; Ok(c) }
pub fn setting(c: &Connection, k: &str) -> Value { c.query_row("SELECT value FROM settings WHERE key=?", [k], |r| r.get::<_, String>(0)).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or(Value::Null) }
pub fn set_setting(c: &Connection, k: &str, v: &Value) -> R<()> { c.execute("INSERT INTO settings(key,value) VALUES(?,?) ON CONFLICT(key) DO UPDATE SET value=excluded.value", params![k, v.to_string()]).map_err(oops)?; Ok(()) }
fn tidy(s: &str, most: usize, what: &str) -> R<String> { let s = s.trim(); if s.is_empty() { return Err(format!("{what} needs a name.")); } if s.chars().count() > most { return Err(format!("That's too long. Keep it under {most} letters.")); } Ok(s.into()) }
fn color(c: &str) -> String { if COLORS.contains(&c) { c.into() } else { "slate".into() } }

// People
pub fn hash(p: &str) -> R<String> { let mut b = [0u8; 16]; getrandom::fill(&mut b).map_err(|e| e.to_string())?; Ok(Argon2::default().hash_password(p.as_bytes(), &SaltString::encode_b64(&b).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?.to_string()) }
/// Takes as long for a name that isn't there, so nobody can fish for names.
pub fn right(h: Option<&str>, p: &str) -> bool { static DUMMY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| hash("nobody").unwrap()); let real = h.is_some(); PasswordHash::new(h.unwrap_or(&DUMMY)).is_ok_and(|h| Argon2::default().verify_password(p.as_bytes(), &h).is_ok()) && real }
fn role(s: &str) -> Role { match s { "admin" => Role::Admin, "kid" => Role::Kid, _ => Role::Adult } }
fn role_name(r: Role) -> &'static str { match r { Role::Admin => "admin", Role::Adult => "adult", Role::Kid => "kid", Role::Screen => "adult" } }
fn person(r: &Row) -> rusqlite::Result<Person> { Ok(Person { id: r.get(0)?, name: r.get(1)?, color: r.get(2)?, role: role(&r.get::<_, String>(3)?), active: r.get(4)? }) }
pub fn people(c: &Connection) -> R<Vec<Person>> { c.prepare_cached("SELECT id,name,color,role,active FROM people ORDER BY id").and_then(|mut s| s.query_map([], person)?.collect()).map_err(oops) }
pub fn password_ok(p: &str, r: Role) -> R<()> { let n = p.chars().count(); let least = if r == Role::Kid { 4 } else { 8 }; if n < least { Err(format!("Use at least {least} characters.")) } else if n > 200 { Err("That password is too long.".into()) } else { Ok(()) } }
pub fn add_person(c: &Connection, name: &str, col: &str, r: Role, pass: &str) -> R<i64> { let name = tidy(name, 40, "This person")?; password_ok(pass, r)?; c.execute("INSERT INTO people(name,color,role,hash) VALUES(?,?,?,?)", params![name, color(col), role_name(r), hash(pass)?]).map_err(|e| if e.to_string().contains("UNIQUE") { format!("There's already someone called {name}.") } else { oops(e) })?; Ok(c.last_insert_rowid()) }
pub fn set_person(c: &Connection, id: i64, v: &Value, me: &Person) -> R<()> {
    let old = people(c)?.into_iter().find(|p| p.id == id).ok_or("That person is gone.")?; let boss = me.role == Role::Admin; if !boss && me.id != id { return Err("Only someone who runs the home can change other people.".into()); }
    let r = match v.get("role").and_then(|r| r.as_str()) { Some(r) if boss => role(r), _ => old.role }; let on = match v.get("active").and_then(|a| a.as_bool()) { Some(a) if boss => a, _ => old.active };
    if old.role == Role::Admin && old.active && (r != Role::Admin || !on) && people(c)?.iter().filter(|p| p.role == Role::Admin && p.active).count() < 2 { return Err("Someone has to run the home. Make another person an admin first.".into()); }
    let name = tidy(v.get("name").and_then(|n| n.as_str()).unwrap_or(&old.name), 40, "This person")?; let col = color(v.get("color").and_then(|n| n.as_str()).unwrap_or(&old.color));
    c.execute("UPDATE people SET name=?,color=?,role=?,active=? WHERE id=?", params![name, col, role_name(r), on, id]).map_err(|e| if e.to_string().contains("UNIQUE") { format!("There's already someone called {name}.") } else { oops(e) })?;
    if let Some(p) = v.get("password").and_then(|p| p.as_str()) { password_ok(p, r)?; if me.id == id { let h: Option<String> = c.query_row("SELECT hash FROM people WHERE id=?", [id], |r| r.get(0)).map_err(oops)?; if !right(h.as_deref(), v.get("old").and_then(|o| o.as_str()).unwrap_or("")) { return Err("Your current password isn't right.".into()); } } c.execute("UPDATE people SET hash=? WHERE id=?", params![hash(p)?, id]).map_err(oops)?; c.execute("DELETE FROM sessions WHERE person=? AND token<>? AND screen=0", params![id, if me.id == id { v.get("_token").and_then(|t| t.as_str()).unwrap_or("") } else { "" }]).map_err(oops)?; }
    if let Some(h) = v.get("remind") && me.id == id { c.execute("UPDATE people SET remind=? WHERE id=?", params![h.as_i64().filter(|h| (0..24).contains(h)), id]).map_err(oops)?; }
    if !on { c.execute("DELETE FROM sessions WHERE person=? AND screen=0", [id]).map_err(oops)?; } Ok(())
}
pub fn sign_in(c: &Connection, name: &str, pass: &str, device: &str) -> R<(String, Person)> { let row: Option<(Person, Option<String>)> = c.query_row("SELECT id,name,color,role,active,hash FROM people WHERE name=? AND active=1", [name.trim()], |r| Ok((person(r)?, r.get(5)?))).optional().map_err(oops)?; let h = row.as_ref().and_then(|r| r.1.as_deref()); if !right(h, pass) { return Err("That name and password don't match.".into()); } let p = row.unwrap().0; Ok((session(c, p.id, device)?, p)) }
pub fn session(c: &Connection, who: i64, device: &str) -> R<String> { let t = fresh(32); let d: String = device.trim().chars().take(80).collect(); c.execute("INSERT INTO sessions(token,person,name,created,seen) VALUES(?,?,?,?,?)", params![digest(&t), who, if d.is_empty() { "A device".into() } else { d }, now(), now()]).map_err(oops)?; Ok(t) }
pub fn who(c: &Connection, token: &str) -> R<Option<Person>> { let d = digest(token); let p = c.query_row("SELECT p.id,p.name,p.color,p.role,p.active,s.seen,s.screen,s.name FROM sessions s JOIN people p ON p.id=s.person WHERE s.token=? AND (p.active=1 OR s.screen=1)", [&d], |r| Ok((if r.get(6)? { Person { id: 0, name: r.get(7)?, color: "ember".into(), role: Role::Screen, active: true } } else { person(r)? }, r.get::<_, i64>(5)?))).optional().map_err(oops)?; if let Some((_, seen)) = &p && now() - seen > 600 { c.execute("UPDATE sessions SET seen=? WHERE token=?", params![now(), d]).ok(); } Ok(p.map(|p| p.0)) }

// Boards
pub fn may_see(b: &Board, p: &Person) -> bool { match &b.share { Share::Everyone => true, Share::Adults => grown(p), Share::Only(v) => v.contains(&p.id) || b.owner == p.id } }
fn board_row(r: &Row) -> rusqlite::Result<Board> { let mut b: Board = serde_json::from_str(&r.get::<_, String>(1)?).map_err(|e| rusqlite::Error::FromSqlConversionFailure(1, rusqlite::types::Type::Text, e.into()))?; b.id = r.get(0)?; b.pos = r.get(2)?; b.archived = r.get(3)?; Ok(b) }
pub fn boards(c: &Connection, p: &Person) -> R<Vec<Board>> { let v: Vec<Board> = c.prepare_cached("SELECT id,body,pos,archived FROM boards ORDER BY pos,id").and_then(|mut s| s.query_map([], board_row)?.collect()).map_err(oops)?; Ok(v.into_iter().filter(|b| may_see(b, p)).collect()) }
pub fn board(c: &Connection, id: i64, p: &Person) -> R<Board> { c.query_row("SELECT id,body,pos,archived FROM boards WHERE id=?", [id], board_row).optional().map_err(oops)?.filter(|b| may_see(b, p)).ok_or("That board isn't there.".into()) }
pub fn can_edit(p: &Person) -> R<()> { match p.role { Role::Kid => Err("Ask a grown-up to change that.".into()), Role::Screen => Err("That can't be changed from a shared screen.".into()), _ => Ok(()) } }
/// For things that only make sense for one person, such as writing in a chat.
pub fn a_person(p: &Person) -> R<()> { if p.role == Role::Screen { Err("That can't be done from a shared screen. Use your own phone or computer.".into()) } else { Ok(()) } }
/// On a shared screen, whoever tapped their face. There they can do what a child can: finish things and tick steps.
pub fn acting(c: &Connection, me: &Person, v: &Value) -> R<Person> { if me.role != Role::Screen { return Ok(me.clone()); } let i = v["as"].as_i64().ok_or("Tap who did it.")?; let p = people(c)?.into_iter().find(|p| p.id == i && p.active).ok_or("That person is gone.")?; Ok(Person { role: Role::Kid, ..p }) }
fn check_board(b: &mut Board) -> R<()> {
    b.name = tidy(&b.name, 60, "This board")?; b.about = b.about.trim().chars().take(400).collect(); b.color = color(&b.color); if b.columns.len() > 30 || b.groups.len() > 60 || b.rules.len() > 30 { return Err("That's too many for one board.".into()); }
    if b.groups.is_empty() { b.groups.push(Group { id: fresh(4), name: "To do".into(), color: "volt".into() }); } let mut seen = std::collections::HashSet::new();
    for g in &mut b.groups { g.name = tidy(&g.name, 60, "Each group")?; g.color = color(&g.color); if g.id.is_empty() { g.id = fresh(4); } if !seen.insert(g.id.clone()) { return Err("Two groups got the same id.".into()); } }
    seen.clear(); for k in &mut b.columns { k.name = tidy(&k.name, 40, "Each column")?; if k.id.is_empty() { k.id = fresh(4); } if !seen.insert(k.id.clone()) { return Err(format!("There can only be one {} column.", k.name)); } if match &*k.id { "who" => k.kind != Kind::People, "due" => k.kind != Kind::Date, "status" => k.kind != Kind::Status, _ => k.kind == Kind::Status } { return Err(format!("{} can't be that kind of column.", k.name)); } if matches!(k.kind, Kind::Status | Kind::Choice) { if k.options.len() > 40 { return Err("That's too many choices.".into()); } for o in &mut k.options { o.name = tidy(&o.name, 40, "Each choice")?; o.color = color(&o.color); if o.id.is_empty() { o.id = fresh(4); } } if k.kind == Kind::Status && !k.options.iter().any(|o| !o.done) { return Err("Status needs at least one choice that isn't finished.".into()); } } else { k.options.clear(); } k.remind = k.remind.filter(|n| k.kind == Kind::Date && k.id != "due" && *n <= 365); }
    let (g, o): (Vec<_>, Vec<_>) = (b.groups.iter().map(|g| g.id.clone()).collect(), b.columns.iter().filter(|k| k.kind == Kind::Status).flat_map(|k| k.options.iter().map(|o| o.id.clone())).collect()); b.rules.retain(|r| g.contains(&r.to) && (r.when == "done" || o.contains(&r.when))); Ok(())
}
fn body(b: &Board) -> String { serde_json::to_string(b).unwrap() }
pub fn add_board(c: &Connection, mut b: Board, me: &Person) -> R<i64> { can_edit(me)?; check_board(&mut b)?; b.owner = me.id; let pos: f64 = c.query_row("SELECT COALESCE(MAX(pos),0)+1 FROM boards", [], |r| r.get(0)).map_err(oops)?; c.execute("INSERT INTO boards(body,pos) VALUES(?,?)", params![body(&b), pos]).map_err(oops)?; Ok(c.last_insert_rowid()) }
pub fn set_board(c: &Connection, id: i64, v: &Value, me: &Person) -> R<()> {
    can_edit(me)?; let old = board(c, id, me)?; let mut j = serde_json::to_value(&old).unwrap(); if let Some(m) = v.as_object() { for (k, x) in m { if !matches!(&**k, "id" | "owner") { j[k] = x.clone(); } } } let mut b: Board = serde_json::from_value(j).map_err(|e| format!("That board isn't right: {e}"))?; check_board(&mut b)?;
    if old.share != b.share && old.owner != me.id && me.role != Role::Admin { return Err("Only whoever made this board can change who sees it.".into()); }
    // Things in a group that has gone move to the first one that's left.
    for g in old.groups.iter().filter(|g| !b.groups.iter().any(|n| n.id == g.id)) { c.execute("UPDATE items SET grp=?, rev=rev+1 WHERE board=? AND grp=?", params![b.groups[0].id, id, g.id]).map_err(oops)?; }
    c.execute("UPDATE boards SET body=?,pos=?,archived=? WHERE id=?", params![body(&b), b.pos, b.archived, id]).map_err(oops)?; Ok(())
}

// Things on boards
const ITEM: &str = "SELECT i.id,i.board,i.grp,i.name,i.vals,i.steps,i.repeat,i.done_at,i.done_by,i.pos,i.created,i.rev,i.trashed,(SELECT COUNT(*) FROM comments k WHERE k.item=i.id),(SELECT d.at FROM dones d WHERE d.item=i.id ORDER BY d.at DESC,d.id DESC LIMIT 1),(SELECT d.person FROM dones d WHERE d.item=i.id ORDER BY d.at DESC,d.id DESC LIMIT 1),(SELECT COUNT(*) FROM files f WHERE f.item=i.id AND f.trashed IS NULL),(SELECT f.id FROM files f WHERE f.item=i.id AND f.trashed IS NULL AND f.width IS NOT NULL ORDER BY f.at,f.rowid LIMIT 1),(SELECT COUNT(*) FROM links l JOIN items o ON o.id=CASE l.a WHEN i.id THEN l.b ELSE l.a END WHERE (l.a=i.id OR l.b=i.id) AND o.trashed IS NULL) FROM items i ";
fn item_row(r: &Row) -> rusqlite::Result<Item> { let j = |i: usize| -> rusqlite::Result<String> { r.get(i) }; let last: Option<i64> = r.get(14)?; let by: Option<i64> = r.get(15)?; Ok(Item { id: r.get(0)?, board: r.get(1)?, group: r.get(2)?, name: r.get(3)?, vals: serde_json::from_str(&j(4)?).unwrap_or_default(), steps: serde_json::from_str(&j(5)?).unwrap_or_default(), repeat: r.get::<_, Option<String>>(6)?.and_then(|s| serde_json::from_str(&s).ok()), done_at: r.get(7)?, done: r.get::<_, Option<i64>>(7)?.is_some(), done_by: r.get(8)?, pos: r.get(9)?, created: r.get(10)?, rev: r.get(11)?, trashed: r.get::<_, Option<i64>>(12)?.is_some(), comments: r.get(13)?, last_done: last.map(|l| (l, by)), files: r.get(16)?, cover: r.get(17)?, links: r.get(18)? }) }
pub fn items(c: &Connection, board: i64) -> R<Vec<Item>> { c.prepare_cached(&format!("{ITEM} WHERE i.board=? AND i.trashed IS NULL ORDER BY i.pos,i.id")).and_then(|mut s| s.query_map([board], item_row)?.collect()).map_err(oops) }
pub fn trashed(c: &Connection, board: i64) -> R<Vec<Item>> { c.prepare_cached(&format!("{ITEM} WHERE i.board=? AND i.trashed IS NOT NULL ORDER BY i.trashed DESC LIMIT 200")).and_then(|mut s| s.query_map([board], item_row)?.collect()).map_err(oops) }
pub fn item(c: &Connection, id: i64, me: &Person) -> R<(Item, Board)> { let i = c.query_row(&format!("{ITEM} WHERE i.id=?"), [id], item_row).optional().map_err(oops)?.ok_or("That isn't there any more.")?; let b = board(c, i.board, me).map_err(|_| "That isn't there any more.")?; Ok((i, b)) }
/// The day in a date, which may have a time after it.
pub fn day(v: Option<&Value>) -> Option<Date> { v?.as_str()?.get(..10)?.parse().ok() }
fn check_val(k: &Column, v: &Value, c: &Connection) -> R<Value> {
    let bad = || format!("That doesn't fit in {}.", k.name); Ok(match k.kind {
        Kind::Status | Kind::Choice => { let s = v.as_str().ok_or_else(bad)?; if !k.options.iter().any(|o| o.id == s) { return Err(bad()); } json!(s) }
        Kind::People => { let all = people(c)?; let v: Vec<i64> = v.as_array().ok_or_else(bad)?.iter().filter_map(|x| x.as_i64()).filter(|i| all.iter().any(|p| p.id == *i)).collect(); json!(v) }
        Kind::Date => { let s = v.as_str().ok_or_else(bad)?; if s.len() == 10 { json!(s.parse::<Date>().map_err(|_| bad())?.to_string()) } else { json!(s.parse::<DateTime>().map_err(|_| bad())?.strftime("%Y-%m-%dT%H:%M").to_string()) } }
        Kind::Text => json!(v.as_str().ok_or_else(bad)?.chars().take(4000).collect::<String>()), Kind::Number | Kind::Money => { let n = v.as_f64().filter(|n| n.abs() < 1e13).ok_or_else(bad)?; json!(if k.kind == Kind::Money { (n * 100.).round() / 100. } else { n }) } Kind::Check => json!(v.as_bool().ok_or_else(bad)?),
        // Only web and mail links, so a link can never run something.
        Kind::Link => { let s = v.as_str().ok_or_else(bad)?.trim(); let s = if s.contains("://") || s.starts_with("mailto:") || s.starts_with("tel:") { s.to_string() } else { format!("https://{s}") }; if s.contains(char::is_whitespace) || s.strip_prefix("https://").is_some_and(|r| !r.split(['/', '?', '#']).next().unwrap_or("").chars().all(|c| c.is_alphanumeric() || ".-:@[]".contains(c))) || !["http://", "https://", "mailto:", "tel:"].iter().any(|p| s.to_lowercase().starts_with(p)) || s.len() > 2000 { return Err("That isn't a web address.".into()); } json!(s) }
    })
}
fn write(c: &Connection, i: &Item) -> R<()> { c.execute("UPDATE items SET board=?,grp=?,name=?,vals=?,steps=?,repeat=?,done_at=?,done_by=?,pos=?,rev=?,trashed=? WHERE id=?", params![i.board, i.group, i.name, serde_json::to_string(&i.vals).unwrap(), serde_json::to_string(&i.steps).unwrap(), i.repeat.as_ref().map(|r| serde_json::to_string(r).unwrap()), i.done_at, i.done_by, i.pos, i.rev, i.trashed.then(now), i.id]).map_err(oops)?; Ok(()) }
fn note(c: &Connection, me: &Person, b: i64, i: Option<i64>, words: &str, before: Option<&Item>, rev: i64, dones: Option<i64>) -> R<i64> { c.execute("INSERT INTO log(at,person,board,item,words,before,rev,dones) VALUES(?,?,?,?,?,?,?,?)", params![now(), me.id, b, i, words, before.map(|b| serde_json::to_string(b).unwrap()), rev, dones]).map_err(oops)?; Ok(c.last_insert_rowid()) }
fn status(b: &Board) -> Option<&Column> { b.columns.iter().find(|k| k.kind == Kind::Status) }
/// Where something goes: after another one, or at the top.
fn place(c: &Connection, board: i64, me: i64, after: Option<i64>) -> R<f64> {
    let list: Vec<(i64, f64)> = c.prepare_cached("SELECT id,pos FROM items WHERE board=? AND id<>? AND trashed IS NULL ORDER BY pos,id").and_then(|mut s| s.query_map([board, me], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()).map_err(oops)?;
    let at = after.and_then(|a| list.iter().position(|x| x.0 == a)).map_or(0, |i| i + 1); let (a, b) = (at.checked_sub(1).map(|i| list[i].1), list.get(at).map(|x| x.1)); let p = match (a, b) { (None, None) => 1., (None, Some(b)) => b - 1., (Some(a), None) => a + 1., (Some(a), Some(b)) => (a + b) / 2. };
    if let (Some(a), Some(b)) = (a, b) && b - a < 1e-6 { for (n, x) in list.iter().enumerate() { c.execute("UPDATE items SET pos=? WHERE id=?", params![n as f64 + 1., x.0]).map_err(oops)?; } return Ok(at as f64 + 0.5); } Ok(p)
}
pub fn add_item(c: &Connection, board_id: i64, v: &Value, me: &Person) -> R<i64> { can_edit(me)?; new_item(c, board_id, v, me, "added it") }
/// From a shared screen: just a name on a list everyone can see, such as milk on the shopping.
pub fn jot(c: &Connection, board_id: i64, v: &Value, me: &Person) -> R<i64> { new_item(c, board_id, &json!({ "name": v["name"], "group": v["group"] }), me, "added it") }
pub fn new_item(c: &Connection, board_id: i64, v: &Value, me: &Person, words: &str) -> R<i64> {
    let b = board(c, board_id, me)?; let name = tidy(v["name"].as_str().unwrap_or(""), 300, "This")?; let group = v["group"].as_str().filter(|g| b.groups.iter().any(|x| x.id == *g)).unwrap_or(&b.groups[0].id).to_string(); let pos: f64 = c.query_row("SELECT COALESCE(MAX(pos),0)+1 FROM items WHERE board=?", [board_id], |r| r.get(0)).map_err(oops)?;
    c.execute("INSERT INTO items(board,grp,name,vals,steps,pos,created) VALUES(?,?,?,'{}','[]',?,?)", params![board_id, group, name, pos, now()]).map_err(oops)?; let id = c.last_insert_rowid(); let mut rest = Map::new(); for k in ["vals", "steps", "repeat", "done"] { if let Some(x) = v.get(k) && !x.is_null() { rest.insert(k.into(), x.clone()); } }
    if let Some(s) = status(&b) && v["vals"].get(&s.id).is_none() && !rest.contains_key("done") && let Some(o) = s.options.iter().find(|o| !o.done) { let vals = rest.entry("vals").or_insert(json!({})); vals[&s.id] = json!(o.id); }
    if !rest.is_empty() { apply(c, id, &Value::Object(rest), &Person { role: Role::Adult, ..me.clone() })?; } let rev = item(c, id, me)?.0.rev; note(c, me, board_id, Some(id), words, None, rev, None)?; Ok(id)
}
struct Did { words: Vec<String>, before: Item, after: Item, dones: Option<i64>, next: Option<Date> }
fn apply(c: &Connection, id: i64, v: &Value, me: &Person) -> R<Did> {
    let (before, mut b) = item(c, id, me)?; let mut i = before.clone(); let mut w: Vec<String> = vec![]; let kid = !grown(me); let m = v.as_object().ok_or("Send what should change.")?; if kid && m.keys().any(|k| !matches!(&**k, "done" | "steps")) { can_edit(me)?; }
    if let Some(n) = v["name"].as_str() { let n = tidy(n, 300, "This")?; if n != i.name { w.push(format!("renamed it from {}", i.name)); i.name = n; } }
    if let Some(to) = v["board"].as_i64() && to != b.id { let nb = board(c, to, me)?; w.push(format!("moved it from {} to {}", b.name, nb.name)); let old = std::mem::take(&mut i.vals); for (k, x) in old { if let Some(col) = nb.columns.iter().find(|n| n.id == k) && let Ok(x) = check_val(col, &x, c) { i.vals.insert(k, x); } } i.board = to; i.group = nb.groups[0].id.clone(); i.pos = place(c, to, id, None)?; b = nb; }
    if let Some(g) = v["group"].as_str() && g != i.group { let n = b.groups.iter().find(|x| x.id == g).ok_or("That group is gone.")?; w.push(format!("moved it to {}", n.name)); i.group = g.into(); }
    if let Some(a) = m.get("after") { i.pos = place(c, i.board, id, a.as_i64())?; }
    let mut done = v["done"].as_bool(); let mut landed: Option<String> = None;
    if let Some(vals) = v["vals"].as_object() { for (k, x) in vals { let col = b.columns.iter().find(|n| n.id == *k).ok_or("That column is gone.")?; if x.is_null() || x.as_str() == Some("") || x.as_array().is_some_and(|a| a.is_empty()) { if i.vals.remove(k).is_some() { w.push(format!("cleared {}", col.name)); } continue; } let x = check_val(col, x, c)?; if i.vals.get(k) == Some(&x) { continue; } let shown = match col.kind { Kind::Status | Kind::Choice => col.options.iter().find(|o| Some(&*o.id) == x.as_str()).map(|o| o.name.clone()), Kind::People => { let p = people(c)?; Some(x.as_array().unwrap().iter().filter_map(|q| p.iter().find(|p| Some(p.id) == q.as_i64())).map(|p| p.name.clone()).collect::<Vec<_>>().join(", ")) } Kind::Check => Some(if x == true { "yes".into() } else { "no".into() }), Kind::Text => None, Kind::Date => Some(x.as_str().unwrap().replace('T', " ")), Kind::Link => None, _ => Some(x.to_string()) }; w.push(match shown { Some(s) => format!("set {} to {s}", col.name), None => format!("changed {}", col.name) }); if col.kind == Kind::Status { let fin = col.options.iter().any(|o| Some(&*o.id) == x.as_str() && o.done); if fin != i.done { done = done.or(Some(fin)); } landed = x.as_str().map(Into::into); } i.vals.insert(k.clone(), x); } }
    if let Some(s) = m.get("steps") { let mut s: Vec<Step> = serde_json::from_value(s.clone()).map_err(|_| "Those steps aren't right.")?; if s.len() > 200 { return Err("That's too many steps.".into()); } for x in &mut s { x.text = tidy(&x.text, 300, "Each step")?; if x.id.is_empty() { x.id = fresh(4); } } if kid && (s.len() != i.steps.len() || s.iter().zip(&i.steps).any(|(a, b)| (&a.id, &a.text) != (&b.id, &b.text))) { can_edit(me)?; } if s != i.steps { let (a, z) = (i.steps.iter().filter(|x| x.done).count(), s.iter().filter(|x| x.done).count()); w.push(if s.len() == i.steps.len() && a != z { format!("{z} of {} steps done", s.len()) } else { "changed the steps".into() }); i.steps = s; } }
    if let Some(r) = m.get("repeat") { if r.is_null() { if i.repeat.take().is_some() { w.push("stopped it repeating".into()); } } else { let mut r: Repeat = serde_json::from_value(r.clone()).map_err(|_| "That repeat isn't right.")?; let all = people(c)?; r.turns.retain(|t| all.iter().any(|p| p.id == *t)); if !b.columns.iter().any(|k| k.id == "due") { return Err("Add a due date column first, so it knows when to come back.".into()); } if day(i.vals.get("due")).is_none() { i.vals.insert("due".into(), json!(today().to_string())); } r.check(day(i.vals.get("due")))?; if !r.turns.is_empty() && !i.vals.contains_key("who") && b.columns.iter().any(|k| k.id == "who") { i.vals.insert("who".into(), json!([r.turns[0]])); } if i.repeat.as_ref() != Some(&r) { w.push("set how it repeats".into()); i.repeat = Some(r); } } }
    else if let Some(r) = &mut i.repeat && m.contains_key("vals") { r.check(day(i.vals.get("due")))?; }
    let (mut dones, mut next) = (None, None);
    if let Some(d) = done && d != i.done { let st = status(&b).map(|s| (s.id.clone(), s.options.clone())); if d {
        c.execute("INSERT INTO dones(item,person,at,due) VALUES(?,?,?,?)", params![id, me.id, now(), i.vals.get("due").and_then(|d| d.as_str())]).map_err(oops)?; dones = Some(c.last_insert_rowid());
        if let Some(r) = i.repeat.clone() { let old = i.vals.get("due").and_then(|d| d.as_str()).unwrap_or("").to_string(); next = r.next(day(i.vals.get("due")), today()); if let Some(n) = next { i.vals.insert("due".into(), json!(format!("{n}{}", old.get(10..).unwrap_or("")))); } if let Some(t) = r.whose(&i.vals.get("who").and_then(|w| w.as_array()).map(|a| a.iter().filter_map(|x| x.as_i64()).collect::<Vec<_>>()).unwrap_or_default()) { i.vals.insert("who".into(), json!([t])); } i.steps.iter_mut().for_each(|s| s.done = false); if let Some((k, o)) = &st && let Some(o) = o.iter().find(|o| !o.done) { i.vals.insert(k.clone(), json!(o.id)); } w = vec!["did it".into()]; }
        else { i.done = true; i.done_at = Some(now()); i.done_by = Some(me.id); if let Some((k, o)) = &st && !o.iter().any(|o| o.done && i.vals.get(k).and_then(|v| v.as_str()) == Some(&o.id)) && let Some(o) = o.iter().find(|o| o.done) { i.vals.insert(k.clone(), json!(o.id)); } w.retain(|x| !x.starts_with("set Status")); w.push("finished it".into()); landed = Some("done".into()); }
    } else { i.done = false; i.done_at = None; i.done_by = None; if let Some((k, o)) = &st && o.iter().any(|o| o.done && i.vals.get(k).and_then(|v| v.as_str()) == Some(&o.id)) && let Some(o) = o.iter().find(|o| !o.done) { i.vals.insert(k.clone(), json!(o.id)); } w.push("opened it again".into()); } }
    if let Some(l) = landed && !m.contains_key("group") { let s = status(&b).and_then(|k| i.vals.get(&k.id)).and_then(|v| v.as_str()).map(String::from); if let Some(r) = b.rules.iter().find(|r| r.when == l || i.done && Some(&r.when) == s.as_ref()) && r.to != i.group { i.group = r.to.clone(); } }
    i.rev += 1; write(c, &i)?; Ok(Did { words: w, before, after: i, dones, next })
}
pub fn set_item(c: &Connection, id: i64, v: &Value, me: &Person) -> R<(i64, Option<Date>)> { let d = apply(c, id, v, me)?; if d.words.is_empty() { return Ok((0, None)); } let n = note(c, me, d.after.board, Some(id), &d.words.join(", "), Some(&d.before), d.after.rev, d.dones)?; Ok((n, d.next)) }
pub fn trash(c: &Connection, id: i64, on: bool, me: &Person) -> R<i64> { can_edit(me)?; let (b, _) = item(c, id, me)?; let mut i = b.clone(); i.trashed = on; i.rev += 1; write(c, &i)?; note(c, me, i.board, Some(id), if on { "put it in the bin" } else { "took it out of the bin" }, Some(&b), i.rev, None) }
/// Puts one thing back as it was, if nothing has happened to it since.
pub fn undo(c: &Connection, id: i64, me: &Person) -> R<i64> {
    let row: Option<(i64, Option<i64>, Option<String>, i64, Option<i64>, bool, Option<i64>)> = c.query_row("SELECT board,item,before,rev,dones,undone,person FROM log WHERE id=?", [id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?))).optional().map_err(oops)?; let (_, Some(it), before, rev, dones, undone, by) = row.ok_or("That can't be undone.")? else { return Err("That can't be undone.".into()) };
    if by != Some(me.id) { can_edit(me)?; } let (now_, _) = item(c, it, me)?; if undone { return Err("That was already undone.".into()); } if now_.rev != rev { return Err("It has changed since, so that can't be undone.".into()); }
    let mut i = match before { Some(b) => serde_json::from_str::<Item>(&b).map_err(|_| "That can't be undone.")?, None => Item { trashed: true, ..now_.clone() } }; board(c, i.board, me)?; i.rev = rev + 1; write(c, &i)?; if let Some(d) = dones { c.execute("DELETE FROM dones WHERE id=?", [d]).map_err(oops)?; } c.execute("UPDATE log SET undone=1 WHERE id=?", [id]).map_err(oops)?; Ok(i.board)
}
pub fn log(c: &Connection, col: &str, id: i64) -> R<Vec<Value>> { c.prepare(&format!("SELECT l.id,l.at,l.person,l.item,l.words,l.undone,i.name,l.rev FROM log l LEFT JOIN items i ON i.id=l.item WHERE l.{col}=? ORDER BY l.id DESC LIMIT 100")).and_then(|mut s| s.query_map([id], |r| Ok(json!({ "id": r.get::<_, i64>(0)?, "at": r.get::<_, i64>(1)?, "person": r.get::<_, Option<i64>>(2)?, "item": r.get::<_, Option<i64>>(3)?, "words": r.get::<_, String>(4)?, "undone": r.get::<_, bool>(5)?, "name": r.get::<_, Option<String>>(6)?, "can": r.get::<_, Option<i64>>(7)?.is_some_and(|r| r > 0) && !r.get::<_, bool>(5)? })))?.collect()).map_err(oops) }

// Things that belong together, such as a filter and the furnace it goes in
pub fn link(c: &Connection, a: i64, b: i64, on: bool, me: &Person) -> R<(i64, i64)> {
    can_edit(me)?; let ((x, _), (y, _)) = (item(c, a, me)?, item(c, b, me)?); if a == b { return Err("Pick something else to link it to.".into()); } let k = params![a.min(b), a.max(b)];
    let n = if on { c.execute("INSERT OR IGNORE INTO links(a,b) VALUES(?,?)", k) } else { c.execute("DELETE FROM links WHERE a=? AND b=?", k) }.map_err(oops)?; if n > 0 { note(c, me, x.board, Some(a), &if on { format!("linked it to {}", y.name) } else { format!("unlinked it from {}", y.name) }, None, -1, None)?; } Ok((x.board, y.board))
}
/// What something is linked to, leaving out what this person can't see.
pub fn linked(c: &Connection, id: i64, me: &Person) -> R<Vec<Item>> { let v: Vec<i64> = c.prepare_cached("SELECT CASE a WHEN ?1 THEN b ELSE a END FROM links WHERE a=?1 OR b=?1").and_then(|mut s| s.query_map([id], |r| r.get(0))?.collect()).map_err(oops)?; Ok(v.into_iter().filter_map(|i| item(c, i, me).ok().map(|x| x.0)).filter(|i| !i.trashed).collect()) }
pub fn log_file(c: &Connection, me: &Person, i: &Item, words: &str) -> R<()> { note(c, me, i.board, Some(i.id), words, None, -1, None).map(|_| ()) }
