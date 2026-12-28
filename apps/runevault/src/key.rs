//! Private keys. Held as PKCS#8 in memory that is wiped when dropped.
use crate::{cert::{KeyKind, key_kind}, der::{self, bits, int, null, octets, oid, only, seq}};
use rand_core::UnwrapErr;
use rsa::pkcs8::{DecodePrivateKey, EncodePrivateKey};
use zeroize::Zeroizing;

pub struct Key { pub pkcs8: Zeroizing<Vec<u8>>, pub spki: Vec<u8>, pub kind: KeyKind }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Make { Rsa2048, Rsa3072, Rsa4096, P256, P384, P521, Ed25519 }
pub const MAKE: [(Make, &str); 7] = [(Make::Rsa2048, "RSA 2048"), (Make::Rsa3072, "RSA 3072"), (Make::Rsa4096, "RSA 4096"), (Make::P256, "EC P-256"), (Make::P384, "EC P-384"), (Make::P521, "EC P-521"), (Make::Ed25519, "Ed25519")];
const RSA: &str = "1.2.840.113549.1.1.1"; const EC: &str = "1.2.840.10045.2.1"; const ED: &str = "1.3.101.112";
const P256: &str = "1.2.840.10045.3.1.7"; const P384: &str = "1.3.132.0.34"; const P521: &str = "1.3.132.0.35";

pub fn rng() -> UnwrapErr<getrandom::SysRng> { UnwrapErr(getrandom::SysRng) }
pub fn random<const N: usize>() -> [u8; N] { let mut b = [0; N]; getrandom::fill(&mut b).expect("the system gave no random numbers"); b }

impl Key {
    /// PKCS#8, not encrypted.
    pub fn read(b: &[u8]) -> Option<Key> {
        let all = only(b, 0x30)?; let mut k = all.kids(); k.next()?.small().filter(|v| *v < 2)?;
        let alg = k.next()?.is(0x30)?; let inner = k.next()?.is(4)?.body; let mut a = alg.kids(); let o = a.next()?.oid()?; let curve = a.next().and_then(|c| c.oid());
        let spki = match o.as_str() {
            RSA => { let mut n = only(inner, 0x30)?.kids(); n.next()?; let (n, e) = (n.next()?.is(2)?, n.next()?.is(2)?); seq(&[&seq(&[&oid(RSA), &null()]), &bits(&seq(&[n.all, e.all]))]) }
            EC => {
                let c = curve.as_deref()?;
                let stated = only(inner, 0x30)?.kids().find(|t| t.tag == 0xa1).and_then(|t| t.kids().next()).and_then(|t| t.bits()).map(|b| b.to_vec());
                let d = only(inner, 0x30)?.kids().nth(1)?.is(4)?.body;
                let made = match c { P256 => p256::SecretKey::from_slice(d).ok()?.public_key().to_sec1_bytes().to_vec(), P384 => p384::SecretKey::from_slice(d).ok()?.public_key().to_sec1_bytes().to_vec(), P521 => p521::SecretKey::from_slice(d).ok()?.public_key().to_sec1_bytes().to_vec(), _ => stated? };
                seq(&[&seq(&[&oid(EC), &oid(c)]), &bits(&made)])
            }
            ED => { let seed: Zeroizing<[u8; 32]> = Zeroizing::new(only(inner, 4)?.body.try_into().ok()?); seq(&[&seq(&[&oid(ED)]), &bits(ed25519_dalek::SigningKey::from_bytes(&seed).verifying_key().as_bytes())]) }
            // A kind we can carry between files but not use. The empty public key says so.
            _ => seq(&[alg.all, &bits(&[])]),
        };
        let kind = key_kind(&spki);
        Some(Key { pkcs8: Zeroizing::new(all.all.to_vec()), spki, kind })
    }
    /// "RSA PRIVATE KEY"
    pub fn read_pkcs1(b: &[u8]) -> Option<Key> { let s = only(b, 0x30)?; if s.kids().count() < 9 { return None; } Key::read(&Zeroizing::new(seq(&[&int(&[0]), &seq(&[&oid(RSA), &null()]), &octets(s.all)]))) }
    /// "EC PRIVATE KEY"
    pub fn read_sec1(b: &[u8]) -> Option<Key> { let s = only(b, 0x30)?; let mut k = s.kids(); if k.next()?.small()? != 1 { return None; } k.next()?.is(4)?; let c = k.find(|t| t.tag == 0xa0)?.kids().next()?; c.oid()?; Key::read(&Zeroizing::new(seq(&[&int(&[0]), &seq(&[&oid(EC), c.all]), &octets(s.all)]))) }
    pub fn make(m: Make) -> Result<Key, String> {
        let bad = |e: &dyn std::fmt::Display| format!("Couldn't make the key: {e}");
        let d = match m {
            Make::Rsa2048 | Make::Rsa3072 | Make::Rsa4096 => rsa::PrivateKey::new(&mut rng(), match m { Make::Rsa2048 => 2048, Make::Rsa3072 => 3072, _ => 4096 }).map_err(|e| bad(&e))?.to_pkcs8_der().map_err(|e| bad(&e))?.to_bytes(),
            Make::P256 => { use p256::elliptic_curve::Generate; p256::SecretKey::generate_from_rng(&mut rng()).to_pkcs8_der().map_err(|e| bad(&e))?.to_bytes() }
            Make::P384 => { use p384::elliptic_curve::Generate; p384::SecretKey::generate_from_rng(&mut rng()).to_pkcs8_der().map_err(|e| bad(&e))?.to_bytes() }
            Make::P521 => { use p521::elliptic_curve::Generate; p521::SecretKey::generate_from_rng(&mut rng()).to_pkcs8_der().map_err(|e| bad(&e))?.to_bytes() }
            Make::Ed25519 => Zeroizing::new(seq(&[&int(&[0]), &seq(&[&oid(ED)]), &octets(&octets(&*Zeroizing::new(random::<32>())))])),
        };
        Key::read(&d).ok_or_else(|| "Couldn't read back the new key.".into())
    }
    pub fn can_sign(&self) -> bool { self.kind.name == "RSA" || ["EC P-256", "EC P-384", "EC P-521", "Ed25519"].contains(&&*self.kind.name) }
    /// The algorithm it signed with, and the signature.
    pub fn sign(&self, msg: &[u8]) -> Result<(Vec<u8>, Vec<u8>), String> {
        use sha2::{Digest, Sha256};
        let bad = |e: &dyn std::fmt::Display| format!("Couldn't sign with this key: {e}");
        Ok(match self.kind.name.as_str() {
            "RSA" => { let k = rsa::PrivateKey::from_pkcs8_der(&self.pkcs8).map_err(|e| bad(&e))?; (seq(&[&oid("1.2.840.113549.1.1.11"), &null()]), k.sign_with_rng(&mut rng(), rsa::Pkcs1v15Sign::new::<Sha256>(), &Sha256::digest(msg)).map_err(|e| bad(&e))?) }
            "EC P-256" => { use p256::ecdsa::{SigningKey, Signature, signature::Signer}; let s: Signature = SigningKey::from_pkcs8_der(&self.pkcs8).map_err(|e| bad(&e))?.sign(msg); (seq(&[&oid("1.2.840.10045.4.3.2")]), s.to_der().as_bytes().to_vec()) }
            "EC P-384" => { use p384::ecdsa::{SigningKey, Signature, signature::Signer}; let s: Signature = SigningKey::from_pkcs8_der(&self.pkcs8).map_err(|e| bad(&e))?.sign(msg); (seq(&[&oid("1.2.840.10045.4.3.3")]), s.to_der().as_bytes().to_vec()) }
            "EC P-521" => { use p521::ecdsa::{SigningKey, Signature, signature::Signer}; let s: Signature = SigningKey::from_pkcs8_der(&self.pkcs8).map_err(|e| bad(&e))?.sign(msg); (seq(&[&oid("1.2.840.10045.4.3.4")]), s.to_der().as_bytes().to_vec()) }
            "Ed25519" => { use ed25519_dalek::Signer; let seed = der::only(&self.pkcs8, 0x30).and_then(|s| s.kids().nth(2)).and_then(|o| only(o.body, 4)).and_then(|o| <[u8; 32]>::try_from(o.body).ok()).map(Zeroizing::new).ok_or("Couldn't read this key.")?; (seq(&[&oid(ED)]), ed25519_dalek::SigningKey::from_bytes(&seed).sign(msg).to_bytes().to_vec()) }
            x => return Err(format!("RuneVault can't sign with {x} keys.")),
        })
    }
    /// Encrypted PKCS#8: AES-256 with the password stretched 600,000 times.
    pub fn sealed(&self, password: &str) -> Result<Vec<u8>, String> {
        use pkcs8::pkcs5::pbes2;
        let salt = random::<16>(); let iv = random::<16>();
        let p = pbes2::Parameters::generate_pbkdf2_sha256_aes256cbc(600_000, &salt, iv).map_err(|e| format!("Couldn't protect the key: {e}"))?;
        pkcs8::PrivateKeyInfoRef::try_from(&self.pkcs8[..]).and_then(|i| i.encrypt_with_params(p, password)).map(|d| d.as_bytes().to_vec()).map_err(|e| format!("Couldn't protect the key: {e}"))
    }
}
