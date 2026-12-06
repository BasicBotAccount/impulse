use std::{ptr, slice};

use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN, CryptProtectData, CryptUnprotectData},
};

/// `data` encrypted for this Windows user: only their account can open it. None when Windows refuses.
pub fn seal(data: &[u8]) -> Option<Vec<u8>> {
    dpapi(data, true)
}

/// What `seal` made, opened; None when it is damaged or another Windows user's.
pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    dpapi(sealed, false)
}

fn dpapi(data: &[u8], seal: bool) -> Option<Vec<u8>> {
    let input = CRYPT_INTEGER_BLOB { cbData: u32::try_from(data.len()).ok()?, pbData: data.as_ptr().cast_mut() };
    let mut out = CRYPT_INTEGER_BLOB { cbData: 0, pbData: ptr::null_mut() };
    let flags = CRYPTPROTECT_UI_FORBIDDEN;
    // SAFETY: `input` outlives the call; on success DPAPI allocates `out`, freed with LocalFree below.
    let ok = unsafe {
        if seal {
            CryptProtectData(&input, ptr::null(), ptr::null(), ptr::null(), ptr::null(), flags, &mut out)
        } else {
            CryptUnprotectData(&input, ptr::null_mut(), ptr::null(), ptr::null(), ptr::null(), flags, &mut out)
        }
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: on success `out` points to `cbData` bytes owned by us.
    let bytes = unsafe { slice::from_raw_parts(out.pbData, out.cbData as usize) }.to_vec();
    // SAFETY: `pbData` was allocated by DPAPI for us, and `bytes` is a copy, so nothing reads it after this.
    unsafe { LocalFree(out.pbData.cast()) };
    Some(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sealed_text_is_not_readable_and_opens_again() {
        let sealed = seal(b"secret-token").unwrap();
        assert!(!sealed.windows(6).any(|window| window == b"secret"));
        assert_eq!(unseal(&sealed).as_deref(), Some(&b"secret-token"[..]));
        assert!(unseal(b"not sealed").is_none());
    }
}
