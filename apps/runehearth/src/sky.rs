//! The weather at home, from Open-Meteo. Nothing is asked for until someone sets a place, and only a rough spot is sent.
use crate::store::*;
use jiff::tz::TimeZone;
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{sync::Mutex, time::{Duration, Instant}};

#[derive(Default)] pub struct Sky { last: Mutex<Last>, one: Mutex<()> }
#[derive(Default)] struct Last { got: Option<(Instant, Value, Value)>, failed: Option<Instant> }
/// Anyone running their own Open-Meteo can point at that.
fn host(k: &str, usual: &str) -> String { std::env::var(k).ok().filter(|s| s.starts_with("http")).map_or(usual.into(), |s| s.trim_end_matches('/').into()) }
fn web() -> ureq::Agent { ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(15))).http_status_as_error(false).build().new_agent() }
fn read(r: ureq::RequestBuilder<ureq::typestate::WithoutBody>) -> R<Value> { let no = || "The weather service didn't answer.".to_string(); let mut a = r.header("user-agent", concat!("RuneHearth/", env!("CARGO_PKG_VERSION"))).call().map_err(|_| no())?; if a.status().as_u16() != 200 { return Err(no()); } a.body_mut().with_config().limit(2 << 20).read_json().map_err(|_| no()) }
pub fn place(c: &Connection) -> Value { setting(c, "weather") }
pub fn put(c: &Connection, me: &Person, v: &Value) -> R<()> {
    can_edit(me)?; if v["place"].is_null() { return set_setting(c, "weather", &Value::Null); } let near = |k: &str, most: f64| v[k].as_f64().filter(|n| n.abs() <= most).map(|n| (n * 100.).round() / 100.).ok_or("Pick a place from the list."); let (lat, lon) = (near("lat", 90.)?, near("lon", 180.)?);
    let name: String = v["place"].as_str().unwrap_or("").trim().chars().take(80).collect(); if name.is_empty() { return Err("Pick a place from the list.".into()); } set_setting(c, "weather", &json!({ "place": name, "lat": lat, "lon": lon, "units": if v["units"] == "f" { "f" } else { "c" } }))
}
pub fn places(q: &str) -> R<Vec<Value>> { let q = q.trim(); if q.chars().count() < 2 { return Ok(vec![]); } let v = read(web().get(format!("{}/v1/search", host("RUNEHEARTH_PLACES", "https://geocoding-api.open-meteo.com"))).query("name", q.chars().take(80).collect::<String>()).query("count", "8").query("language", "en").query("format", "json"))?; Ok(v["results"].as_array().into_iter().flatten().filter_map(|r| { let mut n: Vec<&str> = ["name", "admin1", "country"].iter().filter_map(|k| r[k].as_str()).collect(); n.dedup(); Some(json!({ "place": n.join(", "), "lat": r["latitude"].as_f64()?, "lon": r["longitude"].as_f64()?, "units": if matches!(r["country_code"].as_str(), Some("US" | "BS" | "BZ" | "KY" | "PW" | "LR")) { "f" } else { "c" } })) }).collect()) }
impl Sky {
    /// Asks at most every half hour. If the service can't be reached, what it said last is good for a few hours.
    pub fn now(&self, at: &Value) -> R<Value> {
        if at["lat"].is_null() { return Ok(Value::Null); } let had = |most: u64| { let l = self.last.lock().unwrap_or_else(|e| e.into_inner()); let v = l.got.as_ref().filter(|g| &g.1 == at && g.0.elapsed() < Duration::from_secs(most * 60)).map(|g| g.2.clone()); (v, l.failed.is_some_and(|f| f.elapsed() < Duration::from_secs(120))) };
        if let (Some(v), _) = had(30) { return Ok(v); } let _one = self.one.lock().unwrap_or_else(|e| e.into_inner()); if let (Some(v), _) = had(30) { return Ok(v); } let (old, rest) = had(360); if rest { return old.ok_or("The weather service isn't answering. Trying again in a minute.".into()); }
        match fetch(at) { Ok(v) => { *self.last.lock().unwrap_or_else(|e| e.into_inner()) = Last { got: Some((Instant::now(), at.clone(), v.clone())), failed: None }; Ok(v) } Err(e) => { self.last.lock().unwrap_or_else(|e| e.into_inner()).failed = Some(Instant::now()); old.ok_or(e) } }
    }
}
fn fetch(at: &Value) -> R<Value> {
    // In the home's own time, so the hours line up with what's on the calendar.
    let z = TimeZone::system(); let v = read(web().get(format!("{}/v1/forecast", host("RUNEHEARTH_WEATHER", "https://api.open-meteo.com"))).query("latitude", at["lat"].to_string()).query("longitude", at["lon"].to_string()).query("current", "temperature_2m,apparent_temperature,weather_code,is_day").query("hourly", "temperature_2m,weather_code,precipitation_probability,is_day").query("daily", "weather_code,temperature_2m_max,temperature_2m_min,precipitation_probability_max,sunrise,sunset").query("timezone", z.iana_name().unwrap_or("auto")).query("forecast_days", "8").query("temperature_unit", if at["units"] == "f" { "fahrenheit" } else { "celsius" }))?; shape(&v, at)
}
fn shape(v: &Value, at: &Value) -> R<Value> {
    let rows = |part: &str, f: &dyn Fn(&dyn Fn(&str) -> Value) -> Value| -> Vec<Value> { (0..v[part]["time"].as_array().map_or(0, |a| a.len()).min(400)).map(|i| f(&|k: &str| v[part][k][i].clone())).collect() }; let n = &v["current"]; if n["temperature_2m"].as_f64().is_none() { return Err("The weather service gave an answer that made no sense.".into()); }
    Ok(json!({ "place": at["place"], "units": at["units"], "now": { "temp": n["temperature_2m"], "feels": n["apparent_temperature"], "code": n["weather_code"], "day": n["is_day"] == 1 }, "hours": rows("hourly", &|g| json!({ "at": g("time"), "temp": g("temperature_2m"), "code": g("weather_code"), "rain": g("precipitation_probability"), "day": g("is_day") == 1 })), "days": rows("daily", &|g| json!({ "day": g("time"), "code": g("weather_code"), "high": g("temperature_2m_max"), "low": g("temperature_2m_min"), "rain": g("precipitation_probability_max"), "sunrise": g("sunrise"), "sunset": g("sunset") })) }))
}
#[cfg(test)] mod tests { use super::*;
    #[test] fn an_answer_with_holes_is_fine() { let at = json!({ "place": "Home", "lat": 1, "lon": 2, "units": "c" }); let v = shape(&json!({ "current": { "temperature_2m": -3.2, "weather_code": 71, "is_day": 0 }, "hourly": { "time": ["2027-01-01T00:00", "2027-01-01T01:00"], "temperature_2m": [1.0], "weather_code": [3, 61], "is_day": [0, 1] }, "daily": { "time": ["2027-01-01"] } }), &at).unwrap(); assert_eq!(v["hours"][1]["temp"], Value::Null); assert_eq!(v["hours"][1]["code"], 61); assert_eq!(v["now"]["day"], false); assert_eq!(v["days"][0]["high"], Value::Null); assert!(shape(&json!({ "error": true }), &at).is_err()); }
}
