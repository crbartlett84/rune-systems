//! What came back from a question, and the only way to get at it.
//!
//! The rule: nothing that couldn't be read may pass for nothing being there. An [`Answer`] keeps its contents to
//! itself, and only a [`Ledger`] can open one, writing down how it went. Code that forgets doesn't compile.
use serde::{Deserialize, Serialize};

/// Why something couldn't be read, or not fully.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, PartialOrd, Ord)]
pub enum How {
    /// Azure said no.
    Denied,
    /// It only answers on another network.
    Blocked,
    /// Something else mentions it, and we can't see it.
    Hidden,
    /// Some came back, then it stopped.
    Partial,
    /// It broke, or the answer made no sense.
    Failed,
    /// Mentioned by something, in a place we can see, and not there. Usually deleted.
    Missing,
}
impl How {
    pub fn word(self) -> &'static str { match self { How::Denied => "No permission", How::Blocked => "Network blocked", How::Hidden => "Out of sight", How::Partial => "Cut short", How::Failed => "Didn't work", How::Missing => "Mentioned, not found" } }
}
#[derive(Debug, Clone, PartialEq)]
pub struct Trouble { pub how: How, pub why: String }
impl Trouble { pub fn new(how: How, why: impl Into<String>) -> Self { Self { how, why: why.into() } } }

/// The place a question was about.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Spot { /** What was asked for, such as "Secrets". */ pub what: String, /** Its name. */ pub name: String, pub id: String, pub sub: String, /** What would let us in. */ pub fix: String }
impl Spot {
    pub fn new(what: &str, name: &str, id: &str) -> Self { Self { what: what.into(), name: name.into(), id: id.to_lowercase(), ..Self::default() } }
    pub fn sub(mut self, s: &str) -> Self { self.sub = s.into(); self }
    pub fn fix(mut self, s: impl Into<String>) -> Self { self.fix = s.into(); self }
    /// Stays the same from one refresh to the next.
    pub fn key(&self) -> String { format!("{}|{}", self.what, self.id) }
}

#[must_use = "an answer has to go through the ledger"]
pub struct Answer<T> { got: Vec<T>, trouble: Option<Trouble> }
impl<T> Answer<T> {
    pub fn got(v: Vec<T>) -> Self { Self { got: v, trouble: None } }
    pub fn no(t: Trouble) -> Self { Self { got: vec![], trouble: Some(t) } }
    /// Some of it, and why there isn't more.
    pub fn some(v: Vec<T>, t: Trouble) -> Self { if v.is_empty() { Self::no(t) } else { Self { got: v, trouble: Some(Trouble::new(How::Partial, format!("Only the first {} came back. {}", 0, t.why))) }.count() } }
    pub fn refused(&self) -> bool { self.trouble.as_ref().is_some_and(|t| t.how == How::Denied) }
    fn count(mut self) -> Self { let n = self.got.len(); if let Some(t) = &mut self.trouble { t.why = t.why.replacen("first 0", &format!("first {n}"), 1); } self }
    /// What came back and what went wrong, together. Whoever takes it has to say both.
    pub fn both(self) -> (Vec<T>, Option<Trouble>) { (self.got, self.trouble) }
    /// Changes the contents without opening it.
    pub fn map<U>(self, f: impl FnMut(T) -> Option<U>) -> Answer<U> { Answer { got: self.got.into_iter().filter_map(f).collect(), trouble: self.trouble } }
}

/// One thing that was asked, and how it went.
#[derive(Default, Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Read { pub key: String, pub what: String, pub name: String, pub id: String, pub sub: String, pub count: usize, pub how: Option<How>, pub why: String, pub fix: String }

#[derive(Default)]
pub struct Ledger { reads: Vec<Read>, owed: Vec<Spot> }
impl Ledger {
    /// Promises that these will be asked. Any that aren't show up as a gap at the end.
    pub fn owe(&mut self, s: impl IntoIterator<Item = Spot>) { self.owed.extend(s); }
    /// Opens an answer, and writes down how it went.
    pub fn open<T>(&mut self, s: Spot, a: Answer<T>) -> Vec<T> { self.write(s, a.got.len(), a.trouble); a.got }
    /// Writes down something that couldn't be seen without a question having failed.
    pub fn note(&mut self, s: Spot, t: Trouble) { self.write(s, 0, Some(t)); }
    fn write(&mut self, s: Spot, count: usize, t: Option<Trouble>) {
        let key = s.key(); self.owed.retain(|o| o.key() != key); if let Some(t) = &t { crate::logs::say(crate::logs::Level::Warn, "gap", &format!("{} of {}: {}. {}", s.what, s.name, t.how.word(), t.why)); } let (how, why) = t.map_or((None, String::new()), |t| (Some(t.how), t.why)); self.reads.retain(|r| r.key != key);
        self.reads.push(Read { key, what: s.what, name: s.name, id: s.id, sub: s.sub, count, how, why, fix: s.fix });
    }
    /// Whether something has already gone wrong here.
    pub fn bad(&self, what: &str, id: &str) -> bool { self.how(what, id).is_some() }
    pub fn how(&self, what: &str, id: &str) -> Option<How> { self.reads.iter().find(|r| r.what == what && r.id == id.to_lowercase())?.how }
    pub fn close(mut self) -> Vec<Read> { for s in std::mem::take(&mut self.owed) { self.note(s, Trouble::new(How::Failed, "It was never asked. That's a fault in RuneCloud.")); } self.reads }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn nothing_is_dropped() {
        let mut l = Ledger::default(); let s = |n: &str| Spot::new("Secrets", n, n); l.owe([s("a"), s("b"), s("c")]);
        assert_eq!(l.open(s("a"), Answer::got(vec![1, 2])), [1, 2]); assert!(l.open(s("b"), Answer::<u8>::no(Trouble::new(How::Denied, "no"))).is_empty());
        let r = l.close(); assert_eq!(r.iter().map(|r| (r.name.as_str(), r.how, r.count)).collect::<Vec<_>>(), [("a", None, 2), ("b", Some(How::Denied), 0), ("c", Some(How::Failed), 0)]);
        let a = Answer::some(vec![1, 2, 3], Trouble::new(How::Denied, "Azure said no.")); let mut l = Ledger::default(); assert_eq!(l.open(s("d"), a).len(), 3); let r = l.close(); assert_eq!(r[0].how, Some(How::Partial)); assert_eq!(r[0].why, "Only the first 3 came back. Azure said no.");
    }
}
