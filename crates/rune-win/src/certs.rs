//! Windows' own certificate stores, read only, and whether this PC trusts a certificate.
use crate::{from_ptr, unix_ms, wide};
use std::{mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::Security::Cryptography::*;

pub struct Stored { pub der: Vec<u8>, /** Windows holds its private key. */ pub held: bool, pub friendly: String }
unsafe fn der(c: *const CERT_CONTEXT) -> Vec<u8> { unsafe { std::slice::from_raw_parts((*c).pbCertEncoded, (*c).cbCertEncoded as usize).to_vec() } }

/// Every certificate in a store such as "My", "CA" or "Root". Never needs administrator rights.
pub fn list(machine: bool, store: &str) -> Result<Vec<Stored>, String> {
    unsafe {
        let name = wide(store);
        let place = if machine { CERT_SYSTEM_STORE_LOCAL_MACHINE_ID } else { CERT_SYSTEM_STORE_CURRENT_USER_ID } << CERT_SYSTEM_STORE_LOCATION_SHIFT;
        let s = CertOpenStore(CERT_STORE_PROV_SYSTEM_W, 0, 0, place | CERT_STORE_READONLY_FLAG | CERT_STORE_OPEN_EXISTING_FLAG, name.as_ptr() as _);
        if s.is_null() { return Err(crate::error::explain(windows_sys::Win32::Foundation::GetLastError()).unwrap_or_else(|| "Windows wouldn't open that store.".into())); }
        let mut out = vec![]; let mut c = null();
        loop {
            c = CertEnumCertificatesInStore(s, c);
            if c.is_null() { break; }
            let mut n = 0u32;
            let held = CertGetCertificateContextProperty(c, CERT_KEY_PROV_INFO_PROP_ID, null_mut(), &mut n) != 0;
            let mut n = 0u32; let mut friendly = String::new();
            if CertGetCertificateContextProperty(c, CERT_FRIENDLY_NAME_PROP_ID, null_mut(), &mut n) != 0 && n > 2 { let mut b = vec![0u16; n as usize / 2 + 2]; if CertGetCertificateContextProperty(c, CERT_FRIENDLY_NAME_PROP_ID, b.as_mut_ptr() as _, &mut n) != 0 { friendly = from_ptr(b.as_ptr()); } }
            out.push(Stored { der: der(c), held, friendly });
        }
        CertCloseStore(s, 0);
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Revoked { NotAsked, No, Yes(Option<i64>), Unknown(&'static str) }
#[derive(Clone, Debug)]
pub struct Verdict { pub trusted: bool, pub problems: Vec<&'static str>, /** Leaf first. */ pub chain: Vec<Vec<u8>>, pub revoked: Revoked }

/// Asks Windows about a certificate. `extra` are others that may sit between it and a root.
/// Goes online only when `online` is set.
pub fn trust(cert: &[u8], extra: &[Vec<u8>], online: bool) -> Result<Verdict, String> {
    unsafe {
        let enc = X509_ASN_ENCODING | PKCS_7_ASN_ENCODING;
        let ctx = CertCreateCertificateContext(enc, cert.as_ptr(), cert.len() as u32);
        if ctx.is_null() { return Err("Windows couldn't read this certificate.".into()); }
        let store = CertOpenStore(CERT_STORE_PROV_MEMORY, 0, 0, 0, null());
        for e in extra { CertAddEncodedCertificateToStore(store, enc, e.as_ptr(), e.len() as u32, CERT_STORE_ADD_USE_EXISTING, null_mut()); }
        let mut para: CERT_CHAIN_PARA = zeroed(); para.cbSize = size_of::<CERT_CHAIN_PARA>() as u32;
        let flags = if online { CERT_CHAIN_REVOCATION_CHECK_CHAIN_EXCLUDE_ROOT } else { CERT_CHAIN_CACHE_ONLY_URL_RETRIEVAL | CERT_CHAIN_DISABLE_AUTH_ROOT_AUTO_UPDATE };
        let mut chain: *mut CERT_CHAIN_CONTEXT = null_mut();
        let ok = CertGetCertificateChain(null_mut(), ctx, null(), store, &para, flags, null(), &mut chain);
        let r = if ok == 0 || chain.is_null() { Err("Windows couldn't check this certificate.".into()) } else {
            let status = (*chain).TrustStatus.dwErrorStatus;
            let mut v = Verdict { trusted: false, problems: vec![], chain: vec![], revoked: Revoked::NotAsked };
            let soft = CERT_TRUST_REVOCATION_STATUS_UNKNOWN | CERT_TRUST_IS_OFFLINE_REVOCATION;
            v.trusted = status & !soft == 0;
            for (bit, say) in [
                (CERT_TRUST_IS_REVOKED, "It, or a certificate above it, has been revoked."), (CERT_TRUST_IS_EXPLICIT_DISTRUST, "This PC is set to distrust it."), (CERT_TRUST_IS_NOT_SIGNATURE_VALID, "A signature in its chain doesn't check out."),
                (CERT_TRUST_IS_UNTRUSTED_ROOT, if online { "Its root isn't trusted on this PC." } else { "Its root isn't in this PC's trusted list." }),
                (CERT_TRUST_IS_PARTIAL_CHAIN, if online { "A certificate above it is missing, so the chain can't be finished." } else { "A certificate above it isn't here. Checking online may find it." }),
                (CERT_TRUST_IS_NOT_TIME_VALID, "It, or a certificate above it, is out of date."), (CERT_TRUST_HAS_WEAK_SIGNATURE, "Its chain uses a signature too weak for Windows."),
                (CERT_TRUST_INVALID_BASIC_CONSTRAINTS, "It was signed by a certificate that isn't allowed to sign others."), (CERT_TRUST_INVALID_EXTENSION, "It carries a rule Windows doesn't understand."), (CERT_TRUST_IS_CYCLIC, "Its chain loops back on itself."),
                (CERT_TRUST_HAS_NOT_PERMITTED_NAME_CONSTRAINT | CERT_TRUST_HAS_EXCLUDED_NAME_CONSTRAINT | CERT_TRUST_INVALID_NAME_CONSTRAINTS, "A certificate above it isn't allowed to sign for this name."), (CERT_TRUST_IS_NOT_VALID_FOR_USAGE | CERT_TRUST_INVALID_POLICY_CONSTRAINTS, "Its chain doesn't allow this use."),
            ] { if status & bit != 0 { v.problems.push(say); } }
            if !v.trusted && v.problems.is_empty() { v.problems.push("Windows doesn't trust it."); }
            if (*chain).cChain > 0 {
                let c = &**(*chain).rgpChain;
                let list = std::slice::from_raw_parts(c.rgpElement, c.cElement as usize);
                v.chain = list.iter().map(|e| der((**e).pCertContext)).collect();
                if online && let Some(e) = list.first() {
                    let i = (**e).pRevocationInfo;
                    let state = if i.is_null() { None } else { Some((*i).dwRevocationResult) };
                    v.revoked = match state {
                        _ if list.len() == 1 && status & CERT_TRUST_IS_REVOKED == 0 => Revoked::Unknown("It signed itself, so there's no one to ask."),
                        Some(0) => Revoked::No,
                        Some(0x8009_2010) => { let l = (*i).pCrlInfo; Revoked::Yes(if l.is_null() || (*l).pCrlEntry.is_null() { None } else { let t = (*(*l).pCrlEntry).RevocationDate; unix_ms((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64).map(|m| m as i64) }) }
                        Some(0x8009_2012) | None => Revoked::Unknown("It doesn't say where to ask."),
                        _ => Revoked::Unknown("Its revocation service didn't answer."),
                    };
                }
            }
            Ok(v)
        };
        if !chain.is_null() { CertFreeCertificateChain(chain); }
        CertCloseStore(store, 0); CertFreeCertificateContext(ctx);
        r
    }
}
