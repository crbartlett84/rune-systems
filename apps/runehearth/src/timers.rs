//! Kitchen timers that everyone at home can see, on every device.
use crate::{push::Note, store::*};
use rusqlite::{Connection, Row, params};
use serde_json::{Value, json};

/// Times are in thousandths of a second. Devices' own clocks can be wrong, so they're also told what time it is here.
pub fn clock() -> i64 { jiff::Timestamp::now().as_millisecond() }
fn row(r: &Row) -> rusqlite::Result<Value> { Ok(json!({ "id": r.get::<_, i64>(0)?, "name": r.get::<_, String>(1)?, "secs": r.get::<_, i64>(2)?, "ends": r.get::<_, Option<i64>>(3)?, "left": r.get::<_, Option<i64>>(4)?, "person": r.get::<_, i64>(5)?, "rang": r.get::<_, Option<i64>>(6)?.is_some() })) }
pub fn list(c: &Connection) -> R<Value> { let v: Vec<Value> = c.prepare_cached("SELECT id,name,secs,ends,left,person,rang FROM timers ORDER BY COALESCE(ends,9e18),id").and_then(|mut s| s.query_map([], row)?.collect()).map_err(oops)?; Ok(json!({ "now": clock(), "timers": v })) }
pub fn add(c: &Connection, me: &Person, v: &Value) -> R<i64> {
    let secs = v["secs"].as_f64().map(|s| s.round() as i64).filter(|s| (1..=86_400).contains(s)).ok_or("A timer can be from a second to a day.")?; let n: i64 = c.query_row("SELECT COUNT(*) FROM timers", [], |r| r.get(0)).map_err(oops)?; if n >= 20 { return Err("That's 20 timers already. Stop one first.".into()); }
    let name: String = v["name"].as_str().unwrap_or("").trim().chars().take(60).collect(); c.execute("INSERT INTO timers(name,secs,ends,person) VALUES(?,?,?,?)", params![name, secs, clock() + secs * 1000, me.id]).map_err(oops)?; Ok(c.last_insert_rowid())
}
/// Pause, go, add or stop. Anyone can: whoever is nearest the oven.
pub fn change(c: &Connection, id: i64, v: &Value) -> R<()> {
    let n = clock(); let done = match v["do"].as_str().unwrap_or("") { "stop" => c.execute("DELETE FROM timers WHERE id=?", [id]), "pause" => c.execute("UPDATE timers SET left=MAX(ends-?1,1000),ends=NULL WHERE id=?2 AND ends IS NOT NULL AND rang IS NULL", [n, id]), "go" => c.execute("UPDATE timers SET ends=?1+left,left=NULL WHERE id=?2 AND ends IS NULL", [n, id]),
        // Adding to one that has already rung starts it again from now.
        "add" => { let s = v["secs"].as_i64().filter(|s| (1..=86_400).contains(s)).ok_or("Add from a second to a day.")? * 1000; c.execute("UPDATE timers SET secs=secs+?2/1000,ends=CASE WHEN rang IS NOT NULL THEN ?1+?2 ELSE ends+?2 END,left=left+?2,rang=NULL WHERE id=?3", [n, s, id]) } _ => return Err("Say pause, go, add or stop.".into()) }.map_err(oops)?;
    let there: bool = c.query_row("SELECT EXISTS(SELECT 1 FROM timers WHERE id=?)", [id], |r| r.get(0)).map_err(oops)?; if done == 0 && !there { return Err("That timer isn't there any more.".into()); } Ok(())
}
/// Rings what has run out. Gives who to tell, whether anything changed, and how long until the next one.
pub fn ring(c: &Connection) -> R<(Vec<Note>, bool, Option<i64>)> {
    let n = clock(); let v: Vec<(i64, String, i64)> = c.prepare_cached("SELECT id,name,person FROM timers WHERE rang IS NULL AND ends<=?").and_then(|mut s| s.query_map([n], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()).map_err(oops)?; let mut notes = vec![]; for (id, name, who) in &v { c.execute("UPDATE timers SET rang=? WHERE id=?", [n, *id]).map_err(oops)?; if *who > 0 { notes.push(Note { who: *who, title: if name.is_empty() { "Time's up".into() } else { format!("{name}: time's up") }, text: "The timer you started has finished.".into(), to: "today".into(), tag: format!("timer-{id}") }); } }
    // Nobody came: let it go after a while.
    let old = c.execute("DELETE FROM timers WHERE rang<?", [n - 900_000]).map_err(oops)?; let next: Option<i64> = c.query_row("SELECT MIN(CASE WHEN rang IS NULL THEN ends ELSE rang+900000 END) FROM timers", [], |r| r.get(0)).map_err(oops)?; Ok((notes, !v.is_empty() || old > 0, next.map(|t| (t - n).max(0))))
}
#[cfg(test)] mod tests { use super::*;
    #[test] fn a_timer_from_start_to_ring() {
        let c = Connection::open_in_memory().unwrap(); c.execute_batch(crate::store::TIMERS).unwrap(); let me = Person { id: 7, name: "A".into(), color: "volt".into(), role: Role::Kid, active: true }; let t = add(&c, &me, &json!({ "name": "Pasta", "secs": 600 })).unwrap(); let see = || list(&c).unwrap()["timers"][0].clone(); assert!((see()["ends"].as_i64().unwrap() - clock() - 600_000).abs() < 500);
        change(&c, t, &json!({ "do": "pause" })).unwrap(); assert!(see()["ends"].is_null() && (see()["left"].as_i64().unwrap() - 600_000).abs() < 500); change(&c, t, &json!({ "do": "pause" })).unwrap(); change(&c, t, &json!({ "do": "add", "secs": 60 })).unwrap(); assert!((see()["left"].as_i64().unwrap() - 660_000).abs() < 500); assert_eq!(ring(&c).unwrap().2, None); change(&c, t, &json!({ "do": "go" })).unwrap(); assert!((ring(&c).unwrap().2.unwrap() - 660_000).abs() < 500);
        c.execute("UPDATE timers SET ends=?", [clock() - 5]).unwrap(); let (n, any, _) = ring(&c).unwrap(); assert_eq!((n.len(), n[0].who, any), (1, 7, true)); assert!(see()["rang"].as_bool().unwrap() && ring(&c).unwrap().0.is_empty(), "it rings once"); change(&c, t, &json!({ "do": "add", "secs": 60 })).unwrap(); assert!(!see()["rang"].as_bool().unwrap() && (see()["ends"].as_i64().unwrap() - clock() - 60_000).abs() < 500);
        change(&c, t, &json!({ "do": "stop" })).unwrap(); assert!(change(&c, t, &json!({ "do": "stop" })).is_err() && add(&c, &me, &json!({ "secs": 0 })).is_err() && add(&c, &me, &json!({ "secs": 1e9 })).is_err()); for _ in 0..20 { add(&c, &me, &json!({ "secs": 5 })).unwrap(); } assert!(add(&c, &me, &json!({ "secs": 5 })).is_err());
    }
}
