#![forbid(unsafe_code)]

//! DPAPI is called only through phenoix-win32. The vault may store explicitly authorised
//! Roblox OAuth refresh tokens or user-owned private bookmark links. Never store passwords,
//! browser cookies, .ROBLOSECURITY or Roblox Player session cookies.

use std::fmt;
use thiserror::Error;
use zeroize::Zeroizing;

#[derive(Debug, Error)]
pub enum VaultError {
    #[error("secret protection failed")]
    ProtectFailed,
    #[error("secret could not be opened for the current Windows user")]
    UnprotectFailed,
    #[error("secret record was not found")]
    NotFound,
    #[error("secret identifier is not a safe filename")]
    InvalidId,
    #[error("encrypted secret record is invalid or exceeds the size limit")]
    InvalidCiphertext,
    #[error("vault file operation failed")]
    Io(#[from] std::io::Error),
    #[error("Windows DPAPI operation {api} failed (Win32 {code})")]
    Dpapi { api: &'static str, code: u32 },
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

/// Atomic encrypted-file vault backed by current-user Windows DPAPI.
///
/// Use a directory beneath the current user's LocalAppData. The identifier is restricted
/// to a safe filename alphabet. Existing values are replaced through same-volume rename.
#[cfg(windows)]
pub struct DpapiFileVault {
    root: std::path::PathBuf,
}

#[cfg(windows)]
impl DpapiFileVault {
    pub fn new(root: std::path::PathBuf) -> Result<Self, VaultError> {
        std::fs::create_dir_all(&root)?;
        let root = std::fs::canonicalize(root)?;
        Ok(Self { root })
    }

    fn file_path(&self, id: &str) -> Result<std::path::PathBuf, VaultError> {
        let safe = !id.is_empty()
            && id.len() <= 96
            && id
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_');
        if !safe {
            return Err(VaultError::InvalidId);
        }
        Ok(self.root.join(format!("{id}.dpapi")))
    }
}

#[cfg(windows)]
impl SecretVault for DpapiFileVault {
    fn store(&self, id: &str, secret: &SecretBox) -> Result<(), VaultError> {
        use std::io::Write as _;

        let destination = self.file_path(id)?;
        let encrypted =
            phenoix_win32::dpapi::protect_current_user(secret.expose()).map_err(|error| {
                VaultError::Dpapi {
                    api: error.api,
                    code: error.win32_code,
                }
            })?;

        let temporary = self
            .root
            .join(format!("{}.{}.tmp", id, uuid::Uuid::now_v7()));
        let mut file = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        if let Err(error) = file.write_all(&encrypted).and_then(|()| file.sync_all()) {
            let _ = std::fs::remove_file(&temporary);
            return Err(VaultError::Io(error));
        }
        drop(file);

        if let Err(error) =
            phenoix_win32::filesystem::replace_file_atomically(&temporary, &destination)
        {
            let _ = std::fs::remove_file(&temporary);
            return Err(VaultError::Io(error));
        }
        Ok(())
    }

    fn retrieve(&self, id: &str) -> Result<SecretBox, VaultError> {
        use std::io::Read as _;

        let path = self.file_path(id)?;
        let mut file = std::fs::File::open(path)?;
        let length = file.metadata()?.len();
        if length == 0 || length > 1024 * 1024 {
            return Err(VaultError::InvalidCiphertext);
        }
        let mut encrypted = Vec::with_capacity(length as usize);
        file.read_to_end(&mut encrypted)?;
        let plaintext =
            phenoix_win32::dpapi::unprotect_current_user(&encrypted).map_err(|error| {
                VaultError::Dpapi {
                    api: error.api,
                    code: error.win32_code,
                }
            })?;
        Ok(SecretBox::new(plaintext))
    }

    fn delete(&self, id: &str) -> Result<(), VaultError> {
        std::fs::remove_file(self.file_path(id)?)?;
        Ok(())
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    fn vault_replaces_an_existing_encrypted_record() {
        let root = std::env::temp_dir().join(format!("phenoix-vault-{}", uuid::Uuid::now_v7()));
        let vault = DpapiFileVault::new(root.clone()).expect("create vault");
        vault
            .store("bookmark", &SecretBox::new(b"first".to_vec()))
            .expect("store first");
        vault
            .store("bookmark", &SecretBox::new(b"second".to_vec()))
            .expect("replace record");
        let recovered = vault.retrieve("bookmark").expect("retrieve second");
        assert_eq!(recovered.expose(), b"second");
        let _ = std::fs::remove_dir_all(root);
    }
}
