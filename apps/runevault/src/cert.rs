//! What a certificate or a signing request says, in words.
use crate::der::{self, Tlv, hex, only, read};
use sha1::{Digest, Sha1};
use sha2::{Sha224, Sha256, Sha384, Sha512};

#[derive(Clone, Debug, PartialEq, Default)]
pub struct KeyKind { pub name: String, pub bits: usize }
impl KeyKind { pub fn weak(&self) -> bool { self.name == "RSA" && self.bits < 2048 || self.name == "DSA" } }
impl std::fmt::Display for KeyKind { fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result { if self.name == "RSA" || self.name == "DSA" { write!(f, "{} {}", self.name, self.bits) } else { f.write_str(&self.name) } } }

pub type Name = Vec<(String, String)>;
#[derive(Clone, Debug, Default)]
pub struct Exts { pub sans: Vec<String>, pub san_raw: Option<Vec<u8>>, pub ca: bool, pub path: Option<u64>, pub usage: Vec<&'static str>, pub uses: Vec<String>, pub ski: Vec<u8>, pub aki: Vec<u8>, pub ocsp: Vec<String>, pub issuer_at: Vec<String>, pub crl: Vec<String>, pub others: Vec<String>, pub unknown_critical: Vec<String> }
#[derive(Clone, Debug)]
pub struct Cert { pub der: Vec<u8>, pub subject_raw: Vec<u8>, pub issuer_raw: Vec<u8>, pub subject: Name, pub issuer: Name, pub serial: String, pub from: i64, pub to: i64, pub spki: Vec<u8>, pub key: KeyKind, pub signed_with: String, pub x: Exts, pub sha1: String, pub sha256: String, tbs: Vec<u8>, alg: Vec<u8>, sig: Vec<u8> }
#[derive(Clone, Debug)]
pub struct Req { pub der: Vec<u8>, pub subject_raw: Vec<u8>, pub subject: Name, pub spki: Vec<u8>, pub key: KeyKind, pub signed_with: String, pub x: Exts, /** Signed by the key it asks for. */ pub proven: Option<bool> }

pub fn title(n: &Name, x: &Exts) -> String {
    for k in ["CN", "OU", "O"] { if let Some((_, v)) = n.iter().rev().find(|(a, v)| a == k && !v.trim().is_empty()) { return v.clone(); } }
    x.sans.first().or(n.first().map(|p| &p.1)).cloned().unwrap_or_else(|| "No name".into())
}
pub fn full(n: &Name) -> String { n.iter().rev().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join(", ") }

pub fn name(t: Tlv) -> Name {
    let mut out = vec![];
    for rdn in t.kids() { for a in rdn.kids() { let mut k = a.kids(); if let (Some(o), Some(v)) = (k.next().and_then(|o| o.oid()), k.next()) {
        let s = match o.as_str() { "2.5.4.3" => "CN", "2.5.4.4" => "SN", "2.5.4.5" => "Serial", "2.5.4.6" => "C", "2.5.4.7" => "L", "2.5.4.8" => "ST", "2.5.4.9" => "Street", "2.5.4.10" => "O", "2.5.4.11" => "OU", "2.5.4.12" => "Title", "2.5.4.42" => "GivenName", "2.5.4.97" => "OrgID", "1.2.840.113549.1.9.1" => "Email", "0.9.2342.19200300.100.1.25" => "DC", "0.9.2342.19200300.100.1.1" => "UID", x => x };
        out.push((s.to_string(), v.text()));
    } } }
    out
}
pub fn key_kind(spki: &[u8]) -> KeyKind { kind(spki).unwrap_or(KeyKind { name: "Unknown key".into(), bits: 0 }) }
fn kind(spki: &[u8]) -> Option<KeyKind> {
    let s = only(spki, 0x30)?; let mut k = s.kids(); let (alg, b) = (k.next()?, k.next()?.bits()?);
    let mut a = alg.kids(); let (o, p) = (a.next()?.oid()?, a.next());
    let size = |b: &[u8]| { let b = &b[b.iter().position(|x| *x != 0).unwrap_or(b.len())..]; b.first().map_or(0, |f| b.len() * 8 - f.leading_zeros() as usize) };
    let (name, bits) = match o.as_str() {
        "1.2.840.113549.1.1.1" | "1.2.840.113549.1.1.10" => ("RSA".into(), size(only(b, 0x30)?.kids().next()?.body)),
        "1.2.840.10045.2.1" => match p.and_then(|p| p.oid()).as_deref() { Some("1.2.840.10045.3.1.7") => ("EC P-256".into(), 256), Some("1.3.132.0.34") => ("EC P-384".into(), 384), Some("1.3.132.0.35") => ("EC P-521".into(), 521), Some("1.3.132.0.10") => ("EC secp256k1".into(), 256), Some(x) => (format!("EC {x}"), 0), None => ("EC, custom curve".into(), 0) },
        "1.2.840.10040.4.1" => ("DSA".into(), p.and_then(|p| p.kids().next()).map_or(0, |p| size(p.body))),
        "1.3.101.110" => ("X25519".into(), 253), "1.3.101.111" => ("X448".into(), 448), "1.3.101.112" => ("Ed25519".into(), 253), "1.3.101.113" => ("Ed448".into(), 456),
        "2.16.840.1.101.3.4.3.17" => ("ML-DSA-44".into(), 0), "2.16.840.1.101.3.4.3.18" => ("ML-DSA-65".into(), 0), "2.16.840.1.101.3.4.3.19" => ("ML-DSA-87".into(), 0),
        x => (format!("Key type {x}"), 0),
    };
    Some(KeyKind { name, bits })
}
fn alg_name(o: &str) -> String {
    match o { "1.2.840.113549.1.1.2" => "RSA with MD2", "1.2.840.113549.1.1.4" => "RSA with MD5", "1.2.840.113549.1.1.5" | "1.3.14.3.2.29" => "RSA with SHA-1", "1.2.840.113549.1.1.14" => "RSA with SHA-224", "1.2.840.113549.1.1.11" => "RSA with SHA-256", "1.2.840.113549.1.1.12" => "RSA with SHA-384", "1.2.840.113549.1.1.13" => "RSA with SHA-512", "1.2.840.113549.1.1.10" => "RSA-PSS", "1.2.840.10045.4.1" => "ECDSA with SHA-1", "1.2.840.10045.4.3.1" => "ECDSA with SHA-224", "1.2.840.10045.4.3.2" => "ECDSA with SHA-256", "1.2.840.10045.4.3.3" => "ECDSA with SHA-384", "1.2.840.10045.4.3.4" => "ECDSA with SHA-512", "1.3.101.112" => "Ed25519", "1.3.101.113" => "Ed448", "2.16.840.1.101.3.4.3.17" => "ML-DSA-44", "2.16.840.1.101.3.4.3.18" => "ML-DSA-65", "2.16.840.1.101.3.4.3.19" => "ML-DSA-87", x => x }.into()
}
fn use_name(o: &str) -> String {
    match o { "1.3.6.1.5.5.7.3.1" => "Servers (TLS)", "1.3.6.1.5.5.7.3.2" => "Clients (TLS)", "1.3.6.1.5.5.7.3.3" => "Code signing", "1.3.6.1.5.5.7.3.4" => "Email", "1.3.6.1.5.5.7.3.8" => "Time stamping", "1.3.6.1.5.5.7.3.9" => "OCSP signing", "2.5.29.37.0" => "Anything", "1.3.6.1.4.1.311.20.2.2" => "Smart card sign-in", "1.3.6.1.5.2.3.5" => "Domain controller (Kerberos)", "1.3.6.1.5.2.3.4" => "Kerberos client", "1.3.6.1.4.1.311.10.3.4" => "File encryption (EFS)", "1.3.6.1.4.1.311.10.3.4.1" => "File recovery (EFS)", "1.3.6.1.4.1.311.20.2.1" => "Enrolment agent", "1.3.6.1.4.1.311.54.1.2" => "Remote Desktop", "1.3.6.1.4.1.311.67.1.1" => "BitLocker", "1.3.6.1.4.1.311.10.3.12" => "Document signing", "1.3.6.1.5.5.7.3.5" => "IPsec end system", "1.3.6.1.5.5.7.3.17" => "IPsec", x => x }.into()
}
fn alt(t: Tlv) -> Option<String> {
    Some(match t.tag {
        0x82 => String::from_utf8_lossy(t.body).into(), 0x81 => format!("Email {}", String::from_utf8_lossy(t.body)), 0x86 => String::from_utf8_lossy(t.body).into(),
        0x87 if t.body.len() == 4 => std::net::Ipv4Addr::from(<[u8; 4]>::try_from(t.body).ok()?).to_string(),
        0x87 if t.body.len() == 16 => std::net::Ipv6Addr::from(<[u8; 16]>::try_from(t.body).ok()?).to_string(),
        0xa4 => full(&name(t.kids().next()?)),
        0xa0 => { let mut k = t.kids(); let o = k.next()?.oid()?; let v = k.next()?.kids().next()?; if o == "1.3.6.1.4.1.311.20.2.3" { format!("User {}", v.text()) } else { format!("{o}: {}", v.text()) } }
        _ => return None,
    })
}
fn exts(list: Tlv) -> Exts {
    let mut x = Exts::default();
    for e in list.kids() { (|| {
        let mut k = e.kids(); let o = k.next()?.oid()?; let mut v = k.next()?; let mut crit = false;
        if v.tag == 1 { crit = v.body != [0]; v = k.next()?; }
        let (v, _) = read(v.is(4)?.body)?;
        match o.as_str() {
            "2.5.29.17" => { x.san_raw = Some(v.all.to_vec()); x.sans = v.kids().filter_map(alt).collect(); }
            "2.5.29.19" => for p in v.kids() { if p.tag == 1 { x.ca = p.body != [0]; } else { x.path = p.small(); } },
            "2.5.29.15" => { let b = v.is(3)?.body; let b = b.get(1..)?; for (i, n) in ["Signing", "Non-repudiation", "Key encipherment", "Data encipherment", "Key agreement", "Signing certificates", "Signing revocation lists", "Encipher only", "Decipher only"].into_iter().enumerate() { if b.get(i / 8).is_some_and(|y| y & (0x80 >> (i % 8)) != 0) { x.usage.push(n); } } }
            "2.5.29.37" => x.uses = v.kids().filter_map(|t| t.oid()).map(|o| use_name(&o)).collect(),
            "2.5.29.14" => x.ski = v.is(4)?.body.to_vec(),
            "2.5.29.35" => x.aki = v.kids().find(|t| t.tag == 0x80)?.body.to_vec(),
            "1.3.6.1.5.5.7.1.1" => for a in v.kids() { let mut k = a.kids(); let (o, u) = (k.next()?.oid()?, k.next()?); if u.tag == 0x86 { let u = String::from_utf8_lossy(u.body).into(); if o == "1.3.6.1.5.5.7.48.1" { x.ocsp.push(u) } else { x.issuer_at.push(u) } } },
            "2.5.29.31" => for p in v.kids() { for a in p.kids().filter(|t| t.tag == 0xa0).flat_map(|t| t.kids()).filter(|t| t.tag == 0xa0).flat_map(|t| t.kids()) { if a.tag == 0x86 { x.crl.push(String::from_utf8_lossy(a.body).into()) } } },
            _ => {
                let n = match o.as_str() { "2.5.29.32" => "Policies", "1.3.6.1.4.1.11129.2.4.2" => "Public log receipts (CT)", "1.3.6.1.4.1.311.21.7" | "1.3.6.1.4.1.311.20.2" => "Windows template", "1.3.6.1.4.1.311.21.10" => "Windows application policies", "1.3.6.1.4.1.311.25.2" => "Windows account SID", "1.3.6.1.4.1.311.21.1" => "Windows CA version", "2.5.29.30" => "Name constraints", "2.5.29.16" => "Private key period", "2.5.29.36" => "Policy constraints", "1.3.6.1.5.5.7.1.24" => "Must staple", "2.16.840.1.113730.1.1" => "Netscape type", "2.16.840.1.113730.1.13" => "Netscape comment", _ => "" };
                if crit && n.is_empty() { x.unknown_critical.push(o.clone()); }
                x.others.push(if n.is_empty() { o } else { n.into() });
            }
        }
        Some(())
    })(); }
    x
}

impl Cert {
    pub fn read(b: &[u8]) -> Option<Cert> {
        let all = only(b, 0x30)?; let mut k = all.kids(); let (tbs, alg, sig) = (k.next()?.is(0x30)?, k.next()?.is(0x30)?, k.next()?.bits()?);
        let mut t = tbs.kids(); let mut n = t.next()?; if n.tag == 0xa0 { n = t.next()?; }
        let serial = n.is(2)?; t.next()?.is(0x30)?; let issuer = t.next()?.is(0x30)?; let life = t.next()?.is(0x30)?; let subject = t.next()?.is(0x30)?; let spki = t.next()?.is(0x30)?;
        let mut l = life.kids(); let (from, to) = (l.next()?.time()?, l.next()?.time()?);
        let x = t.find(|e| e.tag == 0xa3).and_then(|e| e.kids().next()).map(exts).unwrap_or_default();
        let mut d = serial.body; while d.len() > 1 && d[0] == 0 { d = &d[1..]; }
        Some(Cert { subject_raw: subject.all.into(), issuer_raw: issuer.all.into(), subject: name(subject), issuer: name(issuer), serial: hex(d, ""), from, to, spki: spki.all.into(), key: key_kind(spki.all), signed_with: alg_name(&alg.kids().next()?.oid()?), x, sha1: hex(&Sha1::digest(all.all), ""), sha256: hex(&Sha256::digest(all.all), ""), tbs: tbs.all.into(), alg: alg.all.into(), sig: sig.into(), der: all.all.into() })
    }
    pub fn title(&self) -> String { title(&self.subject, &self.x) }
    /// Names itself as its own signer.
    pub fn is_root(&self) -> bool { self.subject_raw == self.issuer_raw }
    /// Did `by` really sign this? None when the maths isn't one we know.
    pub fn signed_by(&self, by: &Cert) -> Option<bool> { if self.issuer_raw != by.subject_raw { return Some(false); } verify(&by.spki, &self.alg, &self.tbs, &self.sig) }
    pub fn old_hash(&self) -> bool { self.signed_with.contains("SHA-1") || self.signed_with.contains("MD") && !self.signed_with.starts_with("ML") }
}
impl Req {
    pub fn read(b: &[u8]) -> Option<Req> {
        let all = only(b, 0x30)?; let mut k = all.kids(); let (info, alg, sig) = (k.next()?.is(0x30)?, k.next()?.is(0x30)?, k.next()?.bits()?);
        let mut t = info.kids(); t.next()?.small()?; let (subject, spki) = (t.next()?.is(0x30)?, t.next()?.is(0x30)?);
        spki.kids().nth(1)?.bits()?;
        let mut x = Exts::default();
        if let Some(at) = t.find(|e| e.tag == 0xa0) { for a in at.kids() { let mut k = a.kids(); if let (Some(o), Some(v)) = (k.next().and_then(|o| o.oid()), k.next()) && (o == "1.2.840.113549.1.9.14" || o == "1.3.6.1.4.1.311.2.1.14") && let Some(l) = v.kids().next() { x = exts(l); } } }
        Some(Req { subject_raw: subject.all.into(), subject: name(subject), spki: spki.all.into(), key: key_kind(spki.all), signed_with: alg_name(&alg.kids().next()?.oid()?), x, proven: verify(spki.all, alg.all, info.all, sig), der: all.all.into() })
    }
    pub fn title(&self) -> String { title(&self.subject, &self.x) }
}

/// Checks a signature. None when the key or the algorithm isn't one we know.
pub fn verify(spki: &[u8], alg: &[u8], msg: &[u8], sig: &[u8]) -> Option<bool> {
    use rsa::{Pkcs1v15Sign, Pss, PublicKey, BoxedUint};
    let s = only(spki, 0x30)?; let mut k = s.kids(); let (ka, key) = (k.next()?, k.next()?.bits()?);
    let mut ka = ka.kids(); let (ko, curve) = (ka.next()?.oid()?, ka.next().and_then(|p| p.oid()));
    let mut al = only(alg, 0x30)?.kids(); let (o, params) = (al.next()?.oid()?, al.next());
    let digest = |n: usize| -> Vec<u8> { match n { 1 => Sha1::digest(msg).to_vec(), 224 => Sha224::digest(msg).to_vec(), 256 => Sha256::digest(msg).to_vec(), 384 => Sha384::digest(msg).to_vec(), _ => Sha512::digest(msg).to_vec() } };
    if ko == "1.2.840.113549.1.1.1" {
        let mut p = only(key, 0x30)?.kids(); let (n, e) = (p.next()?.is(2)?.body, p.next()?.is(2)?.body);
        let n = &n[n.iter().position(|x| *x != 0)?..];
        if n.len() > 2048 || e.len() > 8 { return None; }
        let bits = (n.len() * 8) as u32;
        let key = PublicKey::new_with_size_limits(BoxedUint::from_be_slice(n, bits.next_multiple_of(64)).ok()?, BoxedUint::from_be_slice(e, 64).ok()?, 512..=16384).ok()?;
        let plain = |n: usize| { let p = match n { 1 => Pkcs1v15Sign::new::<Sha1>(), 224 => Pkcs1v15Sign::new::<Sha224>(), 256 => Pkcs1v15Sign::new::<Sha256>(), 384 => Pkcs1v15Sign::new::<Sha384>(), _ => Pkcs1v15Sign::new::<Sha512>() }; key.verify(p, &digest(n), sig).is_ok() };
        return Some(match o.as_str() {
            "1.2.840.113549.1.1.5" | "1.3.14.3.2.29" => plain(1), "1.2.840.113549.1.1.14" => plain(224), "1.2.840.113549.1.1.11" => plain(256), "1.2.840.113549.1.1.12" => plain(384), "1.2.840.113549.1.1.13" => plain(512),
            "1.2.840.113549.1.1.10" => {
                let h = params.and_then(|p| p.kids().find(|t| t.tag == 0xa0)?.kids().next()?.kids().next()?.oid());
                let salt = params.and_then(|p| p.kids().find(|t| t.tag == 0xa2)?.kids().next()?.small()).unwrap_or(20).min(2048) as usize;
                match h.as_deref() { Some("2.16.840.1.101.3.4.2.1") => key.verify(Pss::<Sha256>::new_with_salt(salt), &digest(256), sig).is_ok(), Some("2.16.840.1.101.3.4.2.2") => key.verify(Pss::<Sha384>::new_with_salt(salt), &digest(384), sig).is_ok(), Some("2.16.840.1.101.3.4.2.3") => key.verify(Pss::<Sha512>::new_with_salt(salt), &digest(512), sig).is_ok(), _ => return None }
            }
            _ => return None,
        });
    }
    if ko == "1.2.840.10045.2.1" {
        let d = digest(match o.as_str() { "1.2.840.10045.4.1" => 1, "1.2.840.10045.4.3.1" => 224, "1.2.840.10045.4.3.2" => 256, "1.2.840.10045.4.3.3" => 384, "1.2.840.10045.4.3.4" => 512, _ => return None });
        macro_rules! ec { ($c:ident) => {{ use $c::ecdsa::{Signature, VerifyingKey, signature::hazmat::PrehashVerifier}; let mut d = d; let need = ($c::ecdsa::Signature::from_der(sig).ok()?.to_bytes().len() / 2 + 1) / 2; while d.len() < need { d.insert(0, 0); } VerifyingKey::from_sec1_bytes(key).ok()?.verify_prehash(&d, &Signature::from_der(sig).ok()?).is_ok() }} }
        return Some(match curve.as_deref()? { "1.2.840.10045.3.1.7" => ec!(p256), "1.3.132.0.34" => ec!(p384), "1.3.132.0.35" => ec!(p521), _ => return None });
    }
    if ko == "1.3.101.112" && o == "1.3.101.112" {
        use ed25519_dalek::{Signature, Verifier, VerifyingKey};
        return Some(VerifyingKey::from_bytes(key.try_into().ok()?).ok()?.verify(msg, &Signature::from_slice(sig).ok()?).is_ok());
    }
    None
}
pub fn ids(spki: &[u8]) -> Vec<u8> { only(spki, 0x30).and_then(|s| s.kids().nth(1)).and_then(|b| b.bits()).map(|b| Sha1::digest(b).to_vec()).unwrap_or_default() }
pub fn date(ms: i64) -> String { let (y, m, d, ..) = der::civil(ms); format!("{y:04}-{m:02}-{d:02}") }
