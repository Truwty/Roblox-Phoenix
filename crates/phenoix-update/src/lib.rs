#![forbid(unsafe_code)]

//! Signed update manifest contracts. Network and swap operations are specified in ARCHITECTURE.md.

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use url::Url;

#[derive(Debug, Error)]
pub enum UpdateError {
    #[error("update manifest signature is invalid")]
    InvalidSignature,
    #[error("update manifest is malformed or violates policy")]
    InvalidManifest,
    #[error("update is a downgrade")]
    Downgrade,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UpdateManifest {
    pub version: Version,
    pub exe_sha256: String,
    pub exe_size: u64,
    pub min_os_build: u32,
    pub download_url: Url,
    pub release_notes: String,
}

/// Verifies the signature over the exact raw manifest bytes before JSON parsing.
pub fn verify_manifest_signature(
    raw_manifest: &[u8],
    signature_bytes: &[u8; 64],
    public_key_bytes: &[u8; 32],
) -> Result<(), UpdateError> {
    let key =
        VerifyingKey::from_bytes(public_key_bytes).map_err(|_| UpdateError::InvalidSignature)?;
    let signature = Signature::from_bytes(signature_bytes);
    key.verify_strict(raw_manifest, &signature)
        .map_err(|_| UpdateError::InvalidSignature)
}

/// Computes the lowercase SHA-256 hex digest of an executable payload.
pub fn sha256_hex(payload: &[u8]) -> String {
    use std::fmt::Write as _;
    let digest = Sha256::digest(payload);
    let mut output = String::with_capacity(64);
    for byte in digest {
        let _ = write!(&mut output, "{byte:02x}");
    }
    output
}
