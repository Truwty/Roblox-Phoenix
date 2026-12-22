#![allow(unsafe_code)]

//! Current-user DPAPI wrappers. No machine-scope flag is ever used.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPT_INTEGER_BLOB, CRYPTPROTECT_UI_FORBIDDEN,
};

const ENTROPY: &[u8] = b"RobloxPhenoix::Vault::v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpapiError {
    pub api: &'static str,
    pub win32_code: u32,
}

impl std::fmt::Display for DpapiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} failed (Win32 {})", self.api, self.win32_code)
    }
}

impl std::error::Error for DpapiError {}

/// Owns a DPAPI-allocated output buffer and wipes it before LocalFree.
/// This applies to decrypted output (plaintext) and encrypted output alike.
struct OutputBlob(CRYPT_INTEGER_BLOB);

impl OutputBlob {
    fn empty() -> Self {
        Self(CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        })
    }

    fn copy_bytes(&self, api: &'static str) -> Result<Vec<u8>, DpapiError> {
        if self.0.cbData > 0 && self.0.pbData.is_null() {
            return Err(DpapiError {
                api,
                win32_code: 13, // ERROR_INVALID_DATA
            });
        }
        if self.0.cbData == 0 {
            return Ok(Vec::new());
        }
        // SAFETY: a successful DPAPI call populated this owned LocalAlloc buffer
        // and cbData is the byte length returned by the operating system.
        let bytes = unsafe {
            std::slice::from_raw_parts(self.0.pbData.cast_const(), self.0.cbData as usize)
        };
        Ok(bytes.to_vec())
    }
}

impl Drop for OutputBlob {
    fn drop(&mut self) {
        if !self.0.pbData.is_null() {
            // SAFETY: DPAPI allocates pbData and transfers ownership to the caller.
            // Wipe exactly cbData bytes before freeing the buffer so unprotected
            // plaintext does not remain in a released LocalAlloc block.
            unsafe {
                std::ptr::write_bytes(self.0.pbData, 0, self.0.cbData as usize);
                let _ = LocalFree(self.0.pbData.cast::<c_void>());
            }
            self.0.pbData = null_mut();
            self.0.cbData = 0;
        }
    }
}

fn input_blob(bytes: &[u8], api: &'static str) -> Result<CRYPT_INTEGER_BLOB, DpapiError> {
    let length = u32::try_from(bytes.len()).map_err(|_| DpapiError {
        api,
        win32_code: 87, // ERROR_INVALID_PARAMETER
    })?;
    Ok(CRYPT_INTEGER_BLOB {
        cbData: length,
        pbData: bytes.as_ptr().cast_mut(),
    })
}

/// Encrypts bytes for the current Windows user with fixed purpose-bound entropy.
pub fn protect_current_user(plaintext: &[u8]) -> Result<Vec<u8>, DpapiError> {
    protect_with_entropy(plaintext, ENTROPY)
}

/// Decrypts a blob protected for the current Windows user and matching product entropy.
pub fn unprotect_current_user(ciphertext: &[u8]) -> Result<Vec<u8>, DpapiError> {
    unprotect_with_entropy(ciphertext, ENTROPY)
}

/// Encrypts bytes with current-user DPAPI and caller-supplied purpose entropy.
pub fn protect_with_entropy(
    plaintext: &[u8],
    entropy: &[u8],
) -> Result<Vec<u8>, DpapiError> {
    let input = input_blob(plaintext, "CryptProtectData")?;
    let entropy_blob = input_blob(entropy, "CryptProtectData")?;
    let mut output = OutputBlob::empty();

    // SAFETY: all input/output blobs live for the duration of the call;
    // reserved and prompt pointers are null; flags forbid UI; importantly,
    // CRYPTPROTECT_LOCAL_MACHINE is not set, so DPAPI defaults to current-user scope.
    let success = unsafe {
        CryptProtectData(
            &input,
            null(),
            &entropy_blob,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output.0,
        )
    };
    if success == 0 {
        // SAFETY: GetLastError has no preconditions and is read immediately after failure.
        return Err(DpapiError {
            api: "CryptProtectData",
            win32_code: unsafe { GetLastError() },
        });
    }
    output.copy_bytes("CryptProtectData")
}

/// Decrypts current-user DPAPI data with the matching purpose entropy.
pub fn unprotect_with_entropy(
    ciphertext: &[u8],
    entropy: &[u8],
) -> Result<Vec<u8>, DpapiError> {
    let input = input_blob(ciphertext, "CryptUnprotectData")?;
    let entropy_blob = input_blob(entropy, "CryptUnprotectData")?;
    let mut output = OutputBlob::empty();

    // SAFETY: all input/output blobs live for the duration of the call;
    // description, reserved and prompt pointers are null; UI is forbidden.
    let success = unsafe {
        CryptUnprotectData(
            &input,
            null_mut(),
            &entropy_blob,
            null(),
            null(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut output.0,
        )
    };
    if success == 0 {
        // SAFETY: GetLastError has no preconditions and is read immediately after failure.
        return Err(DpapiError {
            api: "CryptUnprotectData",
            win32_code: unsafe { GetLastError() },
        });
    }
    output.copy_bytes("CryptUnprotectData")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn current_user_dpapi_round_trip() {
        let original = b"synthetic bookmark secret";
        let protected = protect_current_user(original).expect("DPAPI protect");
        assert_ne!(protected, original);
        let recovered = unprotect_current_user(&protected).expect("DPAPI unprotect");
        assert_eq!(recovered, original);
    }

    #[test]
    fn invalid_ciphertext_is_rejected() {
        assert!(unprotect_current_user(b"not a DPAPI blob").is_err());
    }
}
