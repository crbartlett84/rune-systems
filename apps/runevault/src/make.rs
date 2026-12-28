//! Making certificates and signing requests, and signing other people's.
use crate::{cert::{Cert, Exts, Req, date, ids}, der::*, key::{Key, random}};

#[derive(Clone, Default, Debug)]
pub struct Ask { pub name: String, pub org: String, pub unit: String, pub city: String, pub state: String, pub country: String, /** Host names, addresses, emails: one a line, or split by commas or spaces. */ pub sans: String, pub days: i64, pub ca: bool }

fn subject(a: &Ask) -> Result<Vec<u8>, String> {
    let mut parts = vec![];
    let c = a.country.trim().to_uppercase();
    if !c.is_empty() { if c.len() != 2 || !c.bytes().all(|b| b.is_ascii_uppercase()) { return Err("Country is a two-letter code, such as CA.".into()); } parts.push(set(&[&seq(&[&oid("2.5.4.6"), &tlv(0x13, c.as_bytes())])])); }
    for (o, v, most) in [("2.5.4.8", &a.state, 128), ("2.5.4.7", &a.city, 128), ("2.5.4.10", &a.org, 64), ("2.5.4.11", &a.unit, 64), ("2.5.4.3", &a.name, 64)] {
        let v = v.trim(); if v.is_empty() { continue; }
        if v.chars().count() > most { return Err(format!("\"{}…\" is too long. The limit there is {most} characters.", v.chars().take(24).collect::<String>())); }
        parts.push(set(&[&seq(&[&oid(o), &tlv(0x0c, v.as_bytes())])]));
    }
    if parts.is_empty() { return Err("Give it a name.".into()); }
    Ok(seq(&parts.iter().map(|p| &p[..]).collect::<Vec<_>>()))
}
fn is_host(s: &str) -> bool { let s = s.strip_prefix("*.").unwrap_or(s); !s.is_empty() && s.len() < 254 && s.split('.').all(|l| !l.is_empty() && l.len() < 64 && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')) }
/// The extra names, as the value of the extension.
fn sans(a: &Ask) -> Result<Option<Vec<u8>>, String> {
    let mut all: Vec<Vec<u8>> = vec![];
    let named = a.name.trim();
    // Browsers ignore the common name, so a host name there goes in the list as well.
    let extra = if !a.ca && (is_host(named) && named.contains('.') || named.parse::<std::net::IpAddr>().is_ok()) { named } else { "" };
    for s in std::iter::once(extra).chain(a.sans.split(|c: char| c == ',' || c == ';' || c.is_whitespace())).map(str::trim).filter(|s| !s.is_empty()) {
        let t = if let Ok(ip) = s.parse::<std::net::IpAddr>() { match ip { std::net::IpAddr::V4(v) => tlv(0x87, &v.octets()), std::net::IpAddr::V6(v) => tlv(0x87, &v.octets()) } }
            else if s.is_ascii() && s.contains('@') { tlv(0x81, s.as_bytes()) } else if s.contains("://") { return Err(format!("Use just the host name, without http: {s}")) } else if !s.is_ascii() { return Err(format!("{s} needs its xn-- form.")) } else if is_host(s) { tlv(0x82, s.to_lowercase().as_bytes()) } else { return Err(format!("{s} isn't a host name, address or email.")) };
        if !all.contains(&t) { all.push(t); }
    }
    Ok((!all.is_empty()).then(|| seq(&all.iter().map(|p| &p[..]).collect::<Vec<_>>())))
}
fn ext(o: &str, critical: bool, v: &[u8]) -> Vec<u8> { if critical { seq(&[&oid(o), &[1, 1, 255], &octets(v)]) } else { seq(&[&oid(o), &octets(v)]) } }

/// A signing request for `key`.
pub fn request(a: &Ask, key: &Key) -> Result<Vec<u8>, String> {
    let s = sans(a)?;
    let mut list = vec![];
    if let Some(s) = &s { list.push(ext("2.5.29.17", false, s)); }
    if a.ca { list.push(ext("2.5.29.19", true, &seq(&[&[1, 1, 255]]))); }
    let attrs = if list.is_empty() { vec![] } else { seq(&[&oid("1.2.840.113549.1.9.14"), &set(&[&seq(&list.iter().map(|p| &p[..]).collect::<Vec<_>>())])]) };
    let info = seq(&[&int(&[0]), &subject(a)?, &key.spki, &tlv(0xa0, &attrs)]);
    let (alg, sig) = key.sign(&info)?;
    Ok(seq(&[&info, &alg, &bits(&sig)]))
}
struct Who<'a> { subject: &'a [u8], spki: &'a [u8], sans: Option<&'a [u8]>, ca: bool, days: i64 }
fn issue(w: Who, by: Option<&Cert>, key: &Key, now: i64) -> Result<Vec<u8>, String> {
    if !(1..=36_500).contains(&w.days) { return Err("It can last from 1 day to 100 years.".into()); }
    let from = now - 5 * 60_000; let mut to = now + w.days * 86_400_000;
    if let Some(c) = by {
        if key.spki != c.spki { return Err("That isn't the signing certificate's own key.".into()); }
        if !c.x.ca { return Err(format!("{} isn't allowed to sign certificates.", c.title())); }
        if c.to < now { return Err(format!("{} expired on {}, so nothing it signs would be trusted.", c.title(), date(c.to))); }
        if w.ca && c.x.path == Some(0) { return Err(format!("{} isn't allowed to sign other CAs.", c.title())); }
        to = to.min(c.to);
    }
    let mut serial = random::<16>(); serial[0] = serial[0] & 0x7f | 0x40;
    let ski = ids(w.spki);
    let aki = by.map(|c| if c.x.ski.is_empty() { ids(&c.spki) } else { c.x.ski.clone() }).unwrap_or_else(|| ski.clone());
    let rsa = crate::cert::key_kind(w.spki).name == "RSA";
    let mut list = vec![ext("2.5.29.19", true, &if w.ca { seq(&[&[1, 1, 255]]) } else { seq(&[]) }), ext("2.5.29.15", true, &if w.ca { vec![3, 2, 1, 0x06] } else if rsa { vec![3, 2, 5, 0xa0] } else { vec![3, 2, 7, 0x80] })];
    if !w.ca { list.push(ext("2.5.29.37", false, &seq(&[&oid("1.3.6.1.5.5.7.3.1"), &oid("1.3.6.1.5.5.7.3.2")]))); }
    list.push(ext("2.5.29.14", false, &octets(&ski))); list.push(ext("2.5.29.35", false, &seq(&[&tlv(0x80, &aki)])));
    if let Some(s) = w.sans { list.push(ext("2.5.29.17", false, s)); }
    let exts = tlv(0xa3, &seq(&list.iter().map(|p| &p[..]).collect::<Vec<_>>()));
    // The algorithm is named inside what gets signed, so ask the key for it first.
    let (alg, _) = key.sign(b"")?;
    let tbs = seq(&[&tlv(0xa0, &int(&[2])), &int(&serial), &alg, by.map_or(w.subject, |c| &c.subject_raw), &seq(&[&time(from), &time(to)]), w.subject, w.spki, &exts]);
    let (alg, sig) = key.sign(&tbs)?;
    let der = seq(&[&tbs, &alg, &bits(&sig)]);
    let made = Cert::read(&der).ok_or("Couldn't read back the new certificate.")?;
    // Never hand over a certificate whose signature doesn't check out.
    let ok = crate::cert::Cert::signed_by(&made, by.unwrap_or(&made));
    if ok != Some(true) { return Err("The new certificate's signature didn't check out, so it was thrown away.".into()); }
    Ok(der)
}
/// A new certificate for `key`: its own signer, or signed by `by`.
pub fn certificate(a: &Ask, key: &Key, by: Option<(&Cert, &Key)>, now: i64) -> Result<Vec<u8>, String> {
    let (s, x) = (subject(a)?, sans(a)?);
    issue(Who { subject: &s, spki: &key.spki, sans: x.as_deref(), ca: a.ca, days: a.days }, by.map(|b| b.0), by.map_or(key, |b| b.1), now)
}
/// Signs a request. Takes the name, key and alternative names it asks for and nothing else, so a request can't make itself a CA.
pub fn sign(r: &Req, days: i64, by: &Cert, key: &Key, now: i64) -> Result<Vec<u8>, String> {
    match r.proven { Some(true) => {} Some(false) => return Err("This request isn't signed by the key it asks for, so it may have been altered. RuneVault won't sign it.".into()), None => return Err(format!("RuneVault can't check requests signed with {}.", r.signed_with)) }
    if r.key.weak() { return Err(format!("{} is too weak to sign. Ask for a request with RSA 2048 or better.", r.key)); }
    let Exts { san_raw, .. } = &r.x;
    issue(Who { subject: &r.subject_raw, spki: &r.spki, sans: san_raw.as_deref(), ca: false, days }, Some(by), key, now)
}
