#![forbid(unsafe_code)]

//! DPAPI is called only through phenoix-win32. The vault is for user-owned secrets such as
//! private-server bookmark links, never Roblox login cookies or session tokens.

use std::fmt;
use zeroize::Zeroizing;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("secret protection failed")]
    ProtectFailed,
    #[error("secret could not be opened for the current Windows user")]
    UnprotectFailed,
    #[error("secret record was not found")]
    NotFound,
}

/// Plaintext exists only in zeroising memory and is never serialised or formatted.
pub struct SecretBox(Zeroizing<Vec<u8>>);

impl SecretBox {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(Zeroizing::new(bytes))
    }

    pub fn expose(&self) -> &[u8] {
        self.0.as_slice()
    }
}

impl fmt::Debug for SecretBox {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretBox([REDACTED])")
    }
}

/// Platform-independent contract implemented using current-user DPAPI in phenoix-win32.
pub trait SecretVault: Send + Sync {
    fn store(&self, id: &str, secret: &SecretBox) -> Result<(), VaultError>;
    fn retrieve(&self, id: &str) -> Result<SecretBox, VaultError>;
    fn delete(&self, id: &str) -> Result<(), VaultError>;
}
