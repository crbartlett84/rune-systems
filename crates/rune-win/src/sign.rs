//! Is a program file signed, by whom, and does the signature still hold?
//! Most Windows files carry no signature of their own: Windows lists them in a
//! signed catalog instead. Both are checked. Nothing goes online.
use crate::{Handle, text, wide};
use std::{mem::{size_of, zeroed}, ptr::{null, null_mut}};
use windows_sys::Win32::{Foundation::*, Security::{Cryptography::{Catalog::*, *}, WinTrust::*}, Storage::FileSystem::*};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Signature { Signed(String), Unsigned, Bad(String), Unreadable }

const VERIFY: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x00aac56b_cd44_11d0_8cc2_00c04fc295ee);

pub fn check(path: &str) -> Signature {
    unsafe {
        let p = wide(path);
        let f = CreateFileW(p.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_DELETE | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut());
        if f == INVALID_HANDLE_VALUE { return Signature::Unreadable; }
        let f = Handle(f);
        let mut file: WINTRUST_FILE_INFO = zeroed();
        file.cbStruct = size_of::<WINTRUST_FILE_INFO>() as u32;
        file.pcwszFilePath = p.as_ptr();
        file.hFile = f.0;
        let own = verify(WTD_CHOICE_FILE, |d| d.Anonymous.pFile = &mut file);
        if own != Signature::Unsigned { return own; }
        catalog(&p, &f).unwrap_or(Signature::Unsigned)
    }
}

unsafe fn verify(choice: u32, set: impl FnOnce(&mut WINTRUST_DATA)) -> Signature {
    unsafe {
        let mut d: WINTRUST_DATA = zeroed();
        d.cbStruct = size_of::<WINTRUST_DATA>() as u32;
        d.dwUIChoice = WTD_UI_NONE;
        d.fdwRevocationChecks = WTD_REVOKE_NONE;
        d.dwUnionChoice = choice;
        d.dwStateAction = WTD_STATEACTION_VERIFY;
        d.dwProvFlags = WTD_CACHE_ONLY_URL_RETRIEVAL | WTD_REVOCATION_CHECK_NONE;
        set(&mut d);
        let mut id = VERIFY;
        let r = WinVerifyTrust(INVALID_HANDLE_VALUE as _, &mut id, &mut d as *mut _ as _);
        let who = signer(d.hWVTStateData);
        d.dwStateAction = WTD_STATEACTION_CLOSE;
        WinVerifyTrust(INVALID_HANDLE_VALUE as _, &mut id, &mut d as *mut _ as _);
        match r as u32 {
            0 => Signature::Signed(who.unwrap_or_else(|| "Unknown signer".into())),
            0x800B0100 | 0x800B0003 | 0x800B0001 => Signature::Unsigned,
            0x80096010 => Signature::Bad("The file was changed after it was signed".into()),
            0x800B0101 => Signature::Bad("The signing certificate has expired".into()),
            0x800B0109 | 0x800B010A | 0x800B0112 => Signature::Bad("Signed, but Windows doesn't trust who signed it".into()),
            0x800B010C => Signature::Bad("The signing certificate was revoked".into()),
            0x800B0111 | 0x800B0004 => Signature::Bad("This signer is blocked on this PC".into()),
            code => Signature::Bad(format!("Windows couldn't verify the signature (0x{code:08X})")),
        }
    }
}

unsafe fn signer(state: HANDLE) -> Option<String> {
    unsafe {
        let data = WTHelperProvDataFromStateData(state);
        if data.is_null() { return None; }
        let s = WTHelperGetProvSignerFromChain(data, 0, 0, 0);
        if s.is_null() { return None; }
        let c = WTHelperGetProvCertFromChain(s, 0);
        if c.is_null() || (*c).pCert.is_null() { return None; }
        let mut buf = [0u16; 256];
        CertGetNameStringW((*c).pCert, CERT_NAME_SIMPLE_DISPLAY_TYPE, 0, null(), buf.as_mut_ptr(), 256);
        let v = text(&buf);
        (!v.is_empty()).then_some(v)
    }
}

unsafe fn catalog(path: &[u16], f: &Handle) -> Option<Signature> {
    unsafe {
        for algorithm in ["SHA256", "SHA1"] {
            let mut admin = 0isize;
            if CryptCATAdminAcquireContext2(&mut admin, null(), wide(algorithm).as_ptr(), null(), 0) == 0 { continue; }
            let mut hash = [0u8; 64];
            let mut n = 64;
            SetFilePointerEx(f.0, 0, null_mut(), FILE_BEGIN);
            let mut found = None;
            if CryptCATAdminCalcHashFromFileHandle2(admin, f.0, &mut n, hash.as_mut_ptr(), 0) != 0 {
                let c = CryptCATAdminEnumCatalogFromHash(admin, hash.as_ptr(), n, 0, null_mut());
                if c != 0 {
                    let mut info: CATALOG_INFO = zeroed();
                    info.cbStruct = size_of::<CATALOG_INFO>() as u32;
                    if CryptCATCatalogInfoFromContext(c, &mut info, 0) != 0 {
                        let tag = wide(&hash[..n as usize].iter().map(|b| format!("{b:02X}")).collect::<String>());
                        let mut w: WINTRUST_CATALOG_INFO = zeroed();
                        w.cbStruct = size_of::<WINTRUST_CATALOG_INFO>() as u32;
                        w.pcwszCatalogFilePath = info.wszCatalogFile.as_ptr();
                        w.pcwszMemberTag = tag.as_ptr();
                        w.pcwszMemberFilePath = path.as_ptr();
                        w.hMemberFile = f.0;
                        w.pbCalculatedFileHash = hash.as_mut_ptr();
                        w.cbCalculatedFileHash = n;
                        w.hCatAdmin = admin;
                        found = Some(verify(WTD_CHOICE_CATALOG, |d| d.Anonymous.pCatalog = &mut w));
                    }
                    CryptCATAdminReleaseCatalogContext(admin, c, 0);
                }
            }
            CryptCATAdminReleaseContext(admin, 0);
            if found.is_some() { return found; }
        }
        None
    }
}
