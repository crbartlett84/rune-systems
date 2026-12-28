//! Opening whatever turns up, and saving in the format the other end wants.
use crate::{cert::{Cert, Req}, der::{self, int, oid, only, seq, set, tlv}, jks, key::Key};
use base64ct::{Base64, Encoding};
use p12_keystore as p12;
use std::sync::Arc;
use zeroize::Zeroizing;

#[derive(Clone)]
pub enum What { Cert(Arc<Cert>), Req(Arc<Req>), Key }
#[derive(Clone)]
pub struct Item { pub alias: String, pub what: What, pub key: Option<Arc<Key>>, /** Windows keeps the private key. */ pub held: bool }
impl Item {
    pub fn cert(&self) -> Option<&Arc<Cert>> { if let What::Cert(c) = &self.what { Some(c) } else { None } }
    pub fn req(&self) -> Option<&Arc<Req>> { if let What::Req(c) = &self.what { Some(c) } else { None } }
    pub fn title(&self) -> String { match &self.what { What::Cert(c) => c.title(), What::Req(r) => r.title(), What::Key => if self.alias.is_empty() { "Private key".into() } else { self.alias.clone() } } }
    pub fn spki(&self) -> &[u8] { match &self.what { What::Cert(c) => &c.spki, What::Req(r) => &r.spki, What::Key => self.key.as_ref().map_or(&[], |k| &k.spki) } }
}
#[derive(Default)]
pub struct Opened { pub items: Vec<Item>, pub notes: Vec<String>, pub format: &'static str, /** Keys are still locked behind a password. */ pub locked: bool }
#[derive(Debug, PartialEq)]
pub enum OpenErr { /** It needs one, or that wasn't it. */ Password, Bad(String) }

fn cert(b: &[u8], alias: &str) -> Option<Item> { Some(Item { alias: alias.into(), what: What::Cert(Arc::new(Cert::read(b)?)), key: None, held: false }) }
fn key(k: Key, alias: &str) -> Item { Item { alias: alias.into(), what: What::Key, key: Some(Arc::new(k)), held: false } }

/// Opens any file RuneVault knows. The bytes decide what it is, never the file's name.
pub fn open(b: &[u8], password: Option<&str>) -> Result<Opened, OpenErr> {
    let mut o = Opened::default();
    if let Some(f) = jks::is(b) {
        o.format = f;
        for e in jks::read(b, password)? {
            let k = e.key.as_ref().and_then(|k| Key::read(k)).map(Arc::new);
            if e.locked { if password.is_some() { o.notes.push(format!("The key \"{}\" has a password of its own, so it was left out.", e.alias)); } else { o.locked = true; } }
            for (i, c) in e.certs.iter().enumerate() { match cert(c, if i == 0 { &e.alias } else { "" }) { Some(mut c) => { if i == 0 { c.key = k.clone(); } o.items.push(c) } None => o.notes.push(format!("A certificate in \"{}\" couldn't be read.", e.alias)) } }
        }
    } else if b.first() == Some(&0x30) && only(b, 0x30).is_some() { one(b, password, &mut o)?; }
    else { text(b, password, &mut o)?; }
    pair(&mut o);
    if o.items.is_empty() && o.notes.is_empty() { return Err(OpenErr::Bad("There are no certificates or keys in this file.".into())); }
    Ok(o)
}
/// A lone key joins the certificate it belongs to, and repeats are dropped.
fn pair(o: &mut Opened) {
    let mut keep: Vec<Item> = vec![];
    for i in o.items.drain(..) { if let Some(c) = i.cert() && let Some(k) = keep.iter_mut().find(|k| k.cert().is_some_and(|d| d.sha256 == c.sha256)) { if k.key.is_none() { k.key = i.key; } if k.alias.is_empty() { k.alias = i.alias; } } else { keep.push(i) } }
    let keys: Vec<Arc<Key>> = keep.iter().filter(|i| matches!(i.what, What::Key)).filter_map(|i| i.key.clone()).collect();
    for k in keys { let mut used = false; for i in keep.iter_mut().filter(|i| !matches!(i.what, What::Key) && i.spki() == k.spki) { i.key.get_or_insert_with(|| k.clone()); used = true; } if used { keep.retain(|i| !matches!(i.what, What::Key) || i.spki() != k.spki); } }
    o.items = keep;
}
fn one(b: &[u8], password: Option<&str>, o: &mut Opened) -> Result<(), OpenErr> {
    let mut set = |f| if o.format.is_empty() { o.format = f } else if o.format != f { o.format = "PEM file" };
    let top = only(b, 0x30).unwrap(); let kids: Vec<_> = top.kids().take(4).collect();
    let first = kids.first().and_then(|k| k.oid());
    if let Some(i) = cert(b, "") { set("Certificate"); o.items.push(i); return Ok(()); }
    if first.as_deref() == Some("1.2.840.113549.1.7.2") {
        set("PKCS#7 bundle");
        let certs = kids.get(1).and_then(|w| w.kids().next()).and_then(|s| s.kids().find(|t| t.tag == 0xa0)).ok_or_else(|| OpenErr::Bad("This PKCS#7 file holds no certificates.".into()))?;
        for c in certs.kids() { match cert(c.all, "") { Some(i) => o.items.push(i), None => o.notes.push("A certificate in this bundle couldn't be read.".into()) } }
        return Ok(());
    }
    if kids.first().and_then(|k| k.small()) == Some(3) && kids.get(1).is_some_and(|k| k.tag == 0x30 && k.kids().next().is_some_and(|t| t.oid().is_some())) { set("PFX / PKCS#12 keystore"); return pfx(&b[..top.all.len()], password, o); }
    if let Some(r) = Req::read(b) { set("Signing request"); o.items.push(Item { alias: String::new(), what: What::Req(Arc::new(r)), key: None, held: false }); return Ok(()); }
    if let Some(k) = Key::read(b).or_else(|| Key::read_sec1(b)).or_else(|| Key::read_pkcs1(b)) { set("Private key"); o.items.push(key(k, "")); return Ok(()); }
    if kids.len() == 2 && kids[0].tag == 0x30 && kids[1].tag == 4 && kids[0].kids().next().is_some_and(|t| t.oid().is_some()) { set("Private key, with a password"); o.items.push(key(unseal(top.all, password)?, "")); return Ok(()); }
    if kids.len() == 3 && kids[0].tag == 0x30 && kids[2].tag == 3 { set("Revocation list"); o.notes.push("This is a revocation list. RuneVault doesn't show those yet.".into()); return Ok(()); }
    if kids.len() == 2 && kids[1].tag == 3 { o.notes.push("This is a public key on its own, with no certificate.".into()); return Ok(()); }
    Err(OpenErr::Bad("This isn't a certificate, key or keystore RuneVault knows.".into()))
}
fn unseal(b: &[u8], password: Option<&str>) -> Result<Key, OpenErr> {
    let p = password.ok_or(OpenErr::Password)?;
    let i = pkcs8::EncryptedPrivateKeyInfoRef::try_from(b);
    let i = i.map_err(|_| OpenErr::Bad("This key is protected in an old way RuneVault can't open.".into()))?;
    let d = i.decrypt(p).map_err(|_| OpenErr::Password)?;
    Key::read(d.as_bytes()).ok_or(OpenErr::Password)
}
fn pfx(b: &[u8], password: Option<&str>, o: &mut Opened) -> Result<(), OpenErr> {
    // Files exported without a password still carry an empty one.
    let a = p12::Pkcs12Archive::from_pkcs12(b, password.unwrap_or("")).map_err(|e| match e {
        p12::error::Error::MacError(_) | p12::error::Error::UnpadError | p12::error::Error::Pkcs5Error(_) => OpenErr::Password,
        p12::error::Error::InvalidParameters => OpenErr::Bad("This file asks for an unreasonable amount of work to open, so RuneVault stopped.".into()),
        p12::error::Error::UnsupportedEncryptionScheme | p12::error::Error::UnsupportedMacAlgorithm => OpenErr::Bad("This file is protected in a way RuneVault can't open.".into()),
        e => if password.is_none() { OpenErr::Password } else { OpenErr::Bad(format!("This keystore couldn't be read: {e}")) },
    })?;
    for c in &a.certs { match cert(c.cert.as_der(), c.friendly_name.as_deref().unwrap_or("")) { Some(i) => o.items.push(i), None => o.notes.push("A certificate in this keystore couldn't be read.".into()) } }
    for k in &a.keys { match Key::read(k.key.as_der()) { Some(x) => { let n = k.friendly_name.as_deref().unwrap_or(""); if let Some(i) = o.items.iter_mut().find(|i| i.cert().is_some() && i.spki() == x.spki) && i.alias.is_empty() { i.alias = n.into(); } o.items.push(key(x, n)) } None => o.notes.push("A key in this keystore couldn't be read.".into()) } }
    if !a.secrets.is_empty() { o.notes.push(format!("{} secret {} left out. RuneVault only handles key pairs.", a.secrets.len(), if a.secrets.len() == 1 { "key was" } else { "keys were" })); }
    Ok(())
}
fn plain64(s: &str) -> Option<Zeroizing<Vec<u8>>> { let s: Zeroizing<String> = Zeroizing::new(s.chars().filter(|c| !c.is_whitespace()).collect()); Base64::decode_vec(&s).ok().map(Zeroizing::new) }
fn text(b: &[u8], password: Option<&str>, o: &mut Opened) -> Result<(), OpenErr> {
    let s = Zeroizing::new(if b.starts_with(&[0xff, 0xfe]) { char::decode_utf16(b[2..].chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).map(|c| c.unwrap_or(' ')).collect() } else { String::from_utf8_lossy(b).into_owned() });
    let mut rest = &s[..]; let mut any = false;
    while let Some(i) = rest.find("-----BEGIN ") {
        rest = &rest[i + 11..];
        let Some((label, body)) = rest.split_once("-----") else { break };
        let end = format!("-----END {label}-----");
        let Some((body, after)) = body.split_once(&end[..]) else { o.notes.push(format!("A {} is cut short: its last line is missing.", label.to_lowercase())); break };
        rest = after; any = true;
        if label.ends_with("PARAMETERS") { continue; }
        if label == "OPENSSH PRIVATE KEY" { o.notes.push("An OpenSSH key was left out. RuneVault doesn't read those yet.".into()); continue; }
        if body.contains("ENCRYPTED") && body.contains("DEK-Info:") { o.items.push(key(old_pem(label, body, password)?, "")); if o.format.is_empty() { o.format = "Private key, with a password"; } continue; }
        // Some tools write headers before the data.
        let data = body.rsplit_once("\n\n").or_else(|| body.rsplit_once("\r\n\r\n")).filter(|(h, d)| h.contains(':') && !d.trim().is_empty()).map_or(body, |x| x.1);
        let Some(d) = plain64(data) else { o.notes.push(format!("A {} in this file is damaged.", label.to_lowercase())); continue };
        let whole = if label == "TRUSTED CERTIFICATE" { der::read(&d).map_or(&d[..], |t| t.0.all) } else { &d[..] };
        if only(whole, 0x30).is_none() { o.notes.push(format!("A {} in this file is damaged.", label.to_lowercase())); continue; }
        match one(whole, password, o) { Err(OpenErr::Bad(m)) => o.notes.push(m), x => x? }
    }
    if !any { let d = plain64(&s).filter(|d| only(d, 0x30).is_some()).ok_or_else(|| OpenErr::Bad("There are no certificates or keys in this file.".into()))?; one(&d, password, o)?; }
    Ok(())
}
/// Keys that OpenSSL protected before PKCS#8: "Proc-Type: 4,ENCRYPTED".
fn old_pem(label: &str, body: &str, password: Option<&str>) -> Result<Key, OpenErr> {
    use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
    use md5::{Digest, Md5};
    let p = password.ok_or(OpenErr::Password)?; let bad = || OpenErr::Bad("This protected key is damaged.".into());
    let info = body.lines().find_map(|l| l.trim().strip_prefix("DEK-Info:")).ok_or_else(bad)?; let (alg, iv) = info.trim().split_once(',').ok_or_else(bad)?;
    let iv: Vec<u8> = (0..iv.len() / 2).filter_map(|i| u8::from_str_radix(iv.get(i * 2..i * 2 + 2)?, 16).ok()).collect(); if iv.len() < 8 { return Err(bad()); }
    let data: String = body.lines().map(str::trim).filter(|l| !l.contains(':')).collect();
    let mut d = plain64(&data).ok_or_else(bad)?;
    let mut k = Zeroizing::new(vec![]); let mut last = vec![];
    while k.len() < 32 { let mut h = Md5::new(); h.update(&last); h.update(p.as_bytes()); h.update(&iv[..8]); last = h.finalize().to_vec(); k.extend(&last); }
    macro_rules! open { ($c:ty, $n:expr) => { cbc::Decryptor::<$c>::new_from_slices(&k[..$n], &iv).map_err(|_| bad())?.decrypt_padded::<Pkcs7>(&mut d).map_err(|_| OpenErr::Password)?.len() } }
    let n = match alg.trim() { "AES-256-CBC" => open!(aes::Aes256, 32), "AES-192-CBC" => open!(aes::Aes192, 24), "AES-128-CBC" => open!(aes::Aes128, 16), "DES-EDE3-CBC" => open!(des::TdesEde3, 24), x => return Err(OpenErr::Bad(format!("This key is protected with {x}, which RuneVault can't open."))) };
    d.truncate(n);
    if label.starts_with("EC") { Key::read_sec1(&d) } else { Key::read_pkcs1(&d) }.ok_or(OpenErr::Password)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Save { Pem, Der, P7b, Pfx, PfxOld, Jks, Key, Both }
impl Save {
    pub fn name(self) -> &'static str { match self { Save::Pem => "PEM", Save::Der => "DER", Save::P7b => "P7B", Save::Pfx => "PFX", Save::PfxOld => "PFX for old Windows", Save::Jks => "JKS", Save::Key => "Key only", Save::Both => "PEM with key" } }
    pub fn about(self) -> &'static str { match self { Save::Pem => "Text. For Linux, nginx, Apache and most cloud services", Save::Der => "Binary. For Windows, Android and network gear", Save::P7b => "A bundle of certificates, never keys. For Windows and IIS", Save::Pfx => "Certificate, key and chain in one protected file. For Windows, IIS, Azure and Java", Save::PfxOld => "The same, protected the old, weaker way. Only for Windows Server 2016 and earlier", Save::Jks => "Java's old keystore. Only for apps that won't take a PFX", Save::Key => "Just the private key, as PKCS#8", Save::Both => "Key, certificate and chain in one text file. For HAProxy and the like" } }
    pub fn ext(self) -> &'static str { match self { Save::Pem | Save::Both => "pem", Save::Der => "cer", Save::P7b => "p7b", Save::Pfx | Save::PfxOld => "pfx", Save::Jks => "jks", Save::Key => "key" } }
    pub fn has_key(self) -> bool { matches!(self, Save::Pfx | Save::PfxOld | Save::Jks | Save::Key | Save::Both) }
    /// Can't be written without a password.
    pub fn needs_password(self) -> bool { matches!(self, Save::Pfx | Save::PfxOld | Save::Jks) }
}
pub fn pem(label: &str, d: &[u8]) -> String { let b = Zeroizing::new(Base64::encode_string(d)); let mut s = format!("-----BEGIN {label}-----\n"); for l in b.as_bytes().chunks(64) { s.push_str(std::str::from_utf8(l).unwrap()); s.push('\n'); } s.push_str(&format!("-----END {label}-----\n")); s }
/// One thing to save: an item and the certificates above it, nearest first.
pub struct Out<'a> { pub item: &'a Item, pub chain: Vec<Arc<Cert>> }
pub fn save(all: &[Out], how: Save, password: &str, now: i64) -> Result<Zeroizing<Vec<u8>>, String> {
    if how.needs_password() && password.is_empty() { return Err("This format needs a password.".into()); }
    let mut certs: Vec<&Arc<Cert>> = vec![];
    for c in all.iter().filter_map(|o| o.item.cert()).chain(all.iter().flat_map(|o| &o.chain)) { if !certs.iter().any(|d| d.sha256 == c.sha256) { certs.push(c); } }
    let key_pem = |k: &Key| -> Result<Zeroizing<String>, String> { Ok(Zeroizing::new(if password.is_empty() { pem("PRIVATE KEY", &k.pkcs8) } else { pem("ENCRYPTED PRIVATE KEY", &k.sealed(password)?) })) };
    let mut used: Vec<String> = vec![];
    let mut alias = |i: &Item| { let base = if i.alias.trim().is_empty() { i.title() } else { i.alias.clone() }; let mut a = base.clone(); let mut n = 2; while used.iter().any(|u| u.eq_ignore_ascii_case(&a)) { a = format!("{base} {n}"); n += 1; } used.push(a.clone()); a };
    let none = "There's no certificate here to save.";
    Ok(Zeroizing::new(match how {
        Save::Pem => { let mut s: String = certs.iter().map(|c| pem("CERTIFICATE", &c.der)).collect(); for r in all.iter().filter_map(|o| o.item.req()) { s.push_str(&pem("CERTIFICATE REQUEST", &r.der)); } if s.is_empty() { return Err(none.into()); } s.into_bytes() }
        Save::Der => all.iter().find_map(|o| o.item.cert().map(|c| c.der.clone()).or(o.item.req().map(|r| r.der.clone()))).ok_or(none)?,
        Save::P7b => {
            if certs.is_empty() { return Err(none.into()); }
            let list = tlv(0xa0, &certs.iter().flat_map(|c| c.der.clone()).collect::<Vec<_>>());
            seq(&[&oid("1.2.840.113549.1.7.2"), &tlv(0xa0, &seq(&[&int(&[1]), &set(&[]), &seq(&[&oid("1.2.840.113549.1.7.1")]), &list, &set(&[])]))])
        }
        Save::Key => { let mut s = String::new(); for k in all.iter().filter_map(|o| o.item.key.as_ref()) { s.push_str(&key_pem(k)?); } if s.is_empty() { return Err("There's no private key here to save.".into()); } s.into_bytes() }
        Save::Both => { let mut s = String::new(); for o in all { if let Some(k) = &o.item.key { s.push_str(&key_pem(k)?); } } for c in &certs { s.push_str(&pem("CERTIFICATE", &c.der)); } s.into_bytes() }
        Save::Pfx | Save::PfxOld => {
            let mut ks = p12::KeyStore::new(); let bad = |e: p12::error::Error| format!("Couldn't write the keystore: {e}");
            for (n, o) in all.iter().enumerate() {
                let Some(c) = o.item.cert() else { continue }; let own = p12::Certificate::from_der(&c.der).map_err(bad)?;
                let e = match &o.item.key { Some(k) => { let mut v = vec![own]; for c in &o.chain { v.push(p12::Certificate::from_der(&c.der).map_err(bad)?); } p12::KeyStoreEntry::PrivateKeyChain(p12::PrivateKeyChain::new(((n + 1) as u32).to_be_bytes().to_vec(), p12::PrivateKey::from_der(&k.pkcs8).map_err(bad)?, v)) } None => p12::KeyStoreEntry::Certificate(own) };
                ks.add_entry(&alias(o.item), e);
            }
            if ks.entries_len() == 0 { return Err(none.into()); }
            let w = ks.writer(password);
            if how == Save::PfxOld { w.encryption_algorithm(p12::EncryptionAlgorithm::PbeWithShaAnd3KeyTripleDesCbc).encryption_iterations(2000).mac_algorithm(p12::MacAlgorithm::HmacSha1).mac_iterations(2000) } else { w.encryption_iterations(100_000).mac_iterations(100_000) }.write().map_err(bad)?
        }
        Save::Jks => {
            let mut v = vec![];
            for o in all { let Some(c) = o.item.cert() else { continue }; let mut certs = vec![c.der.clone()]; if o.item.key.is_some() { certs.extend(o.chain.iter().map(|c| c.der.clone())); } v.push(jks::Entry { alias: alias(o.item), key: o.item.key.as_ref().map(|k| k.pkcs8.clone()), locked: false, certs }); }
            if v.is_empty() { return Err(none.into()); }
            jks::write(&v, password, now)?
        }
    }))
}
/// The certificates above `c`, nearest first, found among `pool` and proven by signature. Ends early if one is missing.
pub fn chain(c: &Arc<Cert>, pool: &[Arc<Cert>]) -> Vec<Arc<Cert>> {
    let mut out: Vec<Arc<Cert>> = vec![]; let mut at = c.clone();
    while !at.is_root() && out.len() < 12 {
        // Prefer the longest-lived when a CA has been renewed.
        let up = pool.iter().filter(|p| p.sha256 != at.sha256 && at.issuer_raw == p.subject_raw && (at.x.aki.is_empty() || p.x.ski.is_empty() || at.x.aki == p.x.ski) && at.signed_by(p) != Some(false)).max_by_key(|p| p.to).cloned();
        match up { Some(u) if !out.iter().any(|o| o.sha256 == u.sha256) => { out.push(u.clone()); at = u } _ => break }
    }
    out
}
