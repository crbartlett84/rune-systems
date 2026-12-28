//! Java's own keystores: JKS, and reading JCEKS. The format is Sun's, from the days before PKCS#12.
use crate::{der::{null, octets, oid, only, seq}, key::random, store::OpenErr};
use sha1::{Digest, Sha1};
use zeroize::Zeroizing;

pub struct Entry { pub alias: String, pub key: Option<Zeroizing<Vec<u8>>>, pub locked: bool, pub certs: Vec<Vec<u8>> }
const JKS: u32 = 0xfeedfeed; const JCEKS: u32 = 0xcececece;
const SUN: &str = "1.3.6.1.4.1.42.2.17.1.1"; const SUN_JCE: &str = "1.3.6.1.4.1.42.2.19.1";

pub fn is(b: &[u8]) -> Option<&'static str> { match b.get(..4).map(|m| u32::from_be_bytes(m.try_into().unwrap())) { Some(JKS) => Some("JKS keystore"), Some(JCEKS) => Some("JCEKS keystore"), _ => None } }
fn utf16(p: &str) -> Zeroizing<Vec<u8>> { Zeroizing::new(p.encode_utf16().flat_map(|c| c.to_be_bytes()).collect()) }
fn seal(p: &str, b: &[u8]) -> [u8; 20] { let mut h = Sha1::new(); h.update(&*utf16(p)); h.update(b"Mighty Aphrodite"); h.update(b); h.finalize().into() }
struct In<'a>(&'a [u8]);
impl<'a> In<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { if n > self.0.len() { return None; } let (a, b) = self.0.split_at(n); self.0 = b; Some(a) }
    fn n4(&mut self) -> Option<usize> { Some(u32::from_be_bytes(self.take(4)?.try_into().ok()?) as usize) }
    fn n2(&mut self) -> Option<usize> { Some(u16::from_be_bytes(self.take(2)?.try_into().ok()?) as usize) }
    fn text(&mut self) -> Option<String> { let n = self.n2()?; Some(String::from_utf8_lossy(self.take(n)?).into()) }
    fn cert(&mut self, v: usize) -> Option<Vec<u8>> { if v == 2 { self.text()?; } let n = self.n4()?; Some(self.take(n)?.to_vec()) }
}
/// Certificates can be read without a password. Keys can't.
pub fn read(b: &[u8], password: Option<&str>) -> Result<Vec<Entry>, OpenErr> {
    let bad = || OpenErr::Bad("This Java keystore is damaged or cut short.".into());
    if b.len() < 32 { return Err(bad()); }
    let (body, digest) = b.split_at(b.len() - 20);
    if let Some(p) = password && seal(p, body) != digest { return Err(OpenErr::Password); }
    let mut r = In(&body[4..]);
    let (v, n) = (r.n4().filter(|v| *v == 1 || *v == 2).ok_or_else(bad)?, r.n4().ok_or_else(bad)?);
    let mut out = vec![];
    for _ in 0..n {
        let e = (|| {
            let kind = r.n4()?; let alias = r.text()?; r.take(8)?;
            match kind {
                1 => { let n = r.n4()?; let sealed = r.take(n)?; let n = r.n4()?; let mut certs = vec![]; for _ in 0..n { certs.push(r.cert(v)?); } let key = password.and_then(|p| unprotect(sealed, p)); Some(Some(Entry { alias, locked: key.is_none(), key, certs })) }
                2 => Some(Some(Entry { alias, key: None, locked: false, certs: vec![r.cert(v)?] })),
                // A secret key is a serialised Java object; there is no telling where it ends.
                3 => Some(None),
                _ => None,
            }
        })().ok_or_else(bad)?;
        match e { Some(e) => out.push(e), None => break }
    }
    Ok(out)
}
fn unprotect(b: &[u8], password: &str) -> Option<Zeroizing<Vec<u8>>> {
    let mut k = only(b, 0x30)?.kids(); let mut alg = k.next()?.kids(); let data = k.next()?.is(4)?.body;
    match alg.next()?.oid()?.as_str() {
        SUN => {
            if data.len() < 40 { return None; }
            let (salt, rest) = data.split_at(20); let (body, check) = rest.split_at(rest.len() - 20);
            let plain = Zeroizing::new(stream(password, salt, body));
            let mut h = Sha1::new(); h.update(&*utf16(password)); h.update(&*plain);
            (h.finalize()[..] == *check).then_some(plain)
        }
        SUN_JCE => {
            use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
            use md5::Md5;
            let mut p = alg.next()?.kids(); let mut salt: [u8; 8] = p.next()?.is(4)?.body.try_into().ok()?; let n = p.next()?.small().filter(|n| *n <= 10_000_000)?;
            if salt[..4] == salt[4..] { let s = salt; salt[0] = s[3]; salt[1] = s[2]; salt[2] = s[1]; salt[3] = s[0]; }
            let mut all = Zeroizing::new(vec![]);
            for half in salt.chunks(4) { let mut h = half.to_vec(); for _ in 0..n { let mut m = Md5::new(); m.update(&h); m.update(password.as_bytes()); h = m.finalize().to_vec(); } all.extend(h); }
            let mut buf = Zeroizing::new(data.to_vec());
            let len = cbc::Decryptor::<des::TdesEde3>::new_from_slices(&all[..24], &all[24..]).ok()?.decrypt_padded::<Pkcs7>(&mut buf).ok()?.len();
            buf.truncate(len); Some(buf)
        }
        _ => None,
    }
}
fn stream(password: &str, salt: &[u8], b: &[u8]) -> Vec<u8> {
    let p = utf16(password); let mut d = salt.to_vec(); let mut out = Vec::with_capacity(b.len());
    for c in b.chunks(20) { let mut h = Sha1::new(); h.update(&*p); h.update(&d); d = h.finalize().to_vec(); out.extend(c.iter().zip(&d).map(|(a, b)| a ^ b)); }
    out
}
pub fn write(entries: &[Entry], password: &str, now: i64) -> Result<Vec<u8>, String> {
    if password.chars().count() < 6 { return Err("Java needs a keystore password of at least 6 characters.".into()); }
    if !password.is_ascii() { return Err("Java only takes plain letters, digits and symbols in this kind of password.".into()); }
    let mut b = vec![]; let n4 = |b: &mut Vec<u8>, n: usize| b.extend((n as u32).to_be_bytes());
    let text = |b: &mut Vec<u8>, s: &str| { let mut e = s.len().min(60_000); while !s.is_char_boundary(e) { e -= 1; } b.extend((e as u16).to_be_bytes()); b.extend(&s.as_bytes()[..e]); };
    b.extend(JKS.to_be_bytes()); n4(&mut b, 2); n4(&mut b, entries.len());
    for e in entries {
        n4(&mut b, if e.key.is_some() { 1 } else { 2 }); text(&mut b, &e.alias.to_lowercase()); b.extend(now.to_be_bytes());
        if let Some(k) = &e.key {
            let salt = random::<20>(); let mut h = Sha1::new(); h.update(&*utf16(password)); h.update(&**k);
            let sealed = seq(&[&seq(&[&oid(SUN), &null()]), &octets(&[&salt[..], &stream(password, &salt, k), &h.finalize()[..]].concat())]);
            n4(&mut b, sealed.len()); b.extend(sealed); n4(&mut b, e.certs.len());
        }
        for c in &e.certs { text(&mut b, "X.509"); n4(&mut b, c.len()); b.extend(c); if e.key.is_none() { break; } }
    }
    let d = seal(password, &b); b.extend(d); Ok(b)
}
