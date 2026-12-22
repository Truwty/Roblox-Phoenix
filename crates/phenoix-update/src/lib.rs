#![forbid(unsafe_code)]

//! Signed update manifest policy. The release private key must remain outside this repository.
//! Network transport and Windows executable replacement are intentionally separate operations.

use ed25519_dalek::{Signature, VerifyingKey};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use thiserror::Error;
use url::Url;

pub const MAX_MANIFEST_BYTES: usize = 64 * 1024;
pub const MAX_EXECUTABLE_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_RELEASE_NOTES_BYTES: usize = 8 * 1024;

const ALLOWED_RELEASE_HOSTS: &[&str] = &[
    "github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum UpdateError {
    #[error("update manifest signature is invalid")]
    InvalidSignature,
    #[error("update manifest is malformed or violates policy")]
    InvalidManifest,
    #[error("update is not newer than the installed version")]
    Downgrade,
    #[error("update requires a newer Windows build")]
    UnsupportedOs,
    #[error("update manifest exceeds the 64 KiB limit")]
    ManifestTooLarge,
    #[error("update executable is empty or exceeds the 512 MiB limit")]
    ExecutableTooLarge,
    #[error("downloaded executable size or SHA-256 does not match the signed manifest")]
    PayloadMismatch,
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

/// Verifies and validates a signed manifest before any update download is started.
///
/// The release URL is restricted to HTTPS GitHub release hosts. The caller must separately
/// enforce the same host allowlist for every redirect performed by its HTTP transport.
pub fn verify_and_parse_manifest(
    raw_manifest: &[u8],
    signature_bytes: &[u8; 64],
    public_key_bytes: &[u8; 32],
    current_version: &Version,
    current_os_build: u32,
) -> Result<UpdateManifest, UpdateError> {
    if raw_manifest.is_empty() {
        return Err(UpdateError::InvalidManifest);
    }
    if raw_manifest.len() > MAX_MANIFEST_BYTES {
        return Err(UpdateError::ManifestTooLarge);
    }

    // Verify exact bytes first: unauthenticated JSON must not influence update policy.
    verify_manifest_signature(raw_manifest, signature_bytes, public_key_bytes)?;
    let manifest: UpdateManifest =
        serde_json::from_slice(raw_manifest).map_err(|_| UpdateError::InvalidManifest)?;

    if manifest.version <= *current_version {
        return Err(UpdateError::Downgrade);
    }
    if manifest.min_os_build > current_os_build {
        return Err(UpdateError::UnsupportedOs);
    }
    if manifest.exe_size == 0 || manifest.exe_size > MAX_EXECUTABLE_BYTES {
        return Err(UpdateError::ExecutableTooLarge);
    }
    if !is_sha256_hex(&manifest.exe_sha256) {
        return Err(UpdateError::InvalidManifest);
    }
    if !is_allowed_release_url(&manifest.download_url) {
        return Err(UpdateError::InvalidManifest);
    }
    if manifest.release_notes.len() > MAX_RELEASE_NOTES_BYTES
        || manifest
            .release_notes
            .chars()
            .any(|character| character.is_control() && !matches!(character, '\n' | '\r' | '\t'))
    {
        return Err(UpdateError::InvalidManifest);
    }

    Ok(manifest)
}

/// Confirms the complete downloaded executable matches the signed size and digest.
pub fn verify_executable_payload(
    manifest: &UpdateManifest,
    payload: &[u8],
) -> Result<(), UpdateError> {
    if payload.len() as u64 != manifest.exe_size
        || sha256_hex(payload) != manifest.exe_sha256
    {
        return Err(UpdateError::PayloadMismatch);
    }
    Ok(())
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

fn is_sha256_hex(value: &str) -> bool {
    value.len() == 64
        && value
            .bytes()
            .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
}

fn is_allowed_release_url(url: &Url) -> bool {
    if url.scheme() != "https"
        || !url.username().is_empty()
        || url.password().is_some()
        || url.fragment().is_some()
        || url.port_or_known_default() != Some(443)
    {
        return false;
    }

    url.host_str().is_some_and(|host| {
        ALLOWED_RELEASE_HOSTS
            .iter()
            .any(|allowed| host.eq_ignore_ascii_case(allowed))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use ed25519_dalek::{Signer, SigningKey};

    fn signed_manifest(
        version: &str,
        os_build: u32,
        url: &str,
        payload: &[u8],
    ) -> (Vec<u8>, [u8; 64], [u8; 32]) {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let json = serde_json::json!({
            "version": version,
            "exe_sha256": sha256_hex(payload),
            "exe_size": payload.len(),
            "min_os_build": os_build,
            "download_url": url,
            "release_notes": "Test release"
        });
        let raw = serde_json::to_vec(&json).unwrap();
        let signature = key.sign(&raw).to_bytes();
        (raw, signature, key.verifying_key().to_bytes())
    }

    #[test]
    fn accepts_a_valid_signed_manifest_and_exact_payload() {
        let payload = b"synthetic Phenoix executable";
        let (raw, signature, public_key) = signed_manifest(
            "0.2.0",
            19041,
            "https://github.com/Truwty/Roblox-Phoenix/releases/download/v0.2.0/RobloxPhenoix.exe",
            payload,
        );
        let manifest = verify_and_parse_manifest(
            &raw,
            &signature,
            &public_key,
            &Version::parse("0.1.0").unwrap(),
            19045,
        )
        .unwrap();
        verify_executable_payload(&manifest, payload).unwrap();
        assert!(verify_executable_payload(&manifest, b"tampered").is_err());
    }

    #[test]
    fn rejects_an_invalid_signature_before_parsing() {
        let payload = b"synthetic";
        let (raw, mut signature, public_key) = signed_manifest(
            "0.2.0",
            19041,
            "https://github.com/Truwty/Roblox-Phoenix/releases/download/v0.2.0/app.exe",
            payload,
        );
        signature[0] ^= 0x80;
        assert_eq!(
            verify_and_parse_manifest(
                &raw,
                &signature,
                &public_key,
                &Version::parse("0.1.0").unwrap(),
                19045
            )
            .unwrap_err(),
            UpdateError::InvalidSignature
        );
    }

    #[test]
    fn rejects_downgrades_and_unsupported_windows_builds() {
        let payload = b"synthetic";
        let (raw, signature, public_key) = signed_manifest(
            "0.1.0",
            19041,
            "https://github.com/Truwty/Roblox-Phoenix/releases/download/v0.1.0/app.exe",
            payload,
        );
        assert_eq!(
            verify_and_parse_manifest(
                &raw,
                &signature,
                &public_key,
                &Version::parse("0.1.0").unwrap(),
                19045
            )
            .unwrap_err(),
            UpdateError::Downgrade
        );

        let (raw, signature, public_key) = signed_manifest(
            "0.2.0",
            22000,
            "https://github.com/Truwty/Roblox-Phoenix/releases/download/v0.2.0/app.exe",
            payload,
        );
        assert_eq!(
            verify_and_parse_manifest(
                &raw,
                &signature,
                &public_key,
                &Version::parse("0.1.0").unwrap(),
                19045
            )
            .unwrap_err(),
            UpdateError::UnsupportedOs
        );
    }

    #[test]
    fn rejects_untrusted_hosts_and_non_https_urls() {
        let payload = b"synthetic";
        for url in [
            "http://github.com/Truwty/app/releases/download/v0.2.0/app.exe",
            "https://github.com.evil.example/app.exe",
            "https://example.com/app.exe",
            "https://user:pass@github.com/app.exe",
            "https://github.com:8443/app.exe",
        ] {
            let (raw, signature, public_key) = signed_manifest("0.2.0", 19041, url, payload);
            assert_eq!(
                verify_and_parse_manifest(
                    &raw,
                    &signature,
                    &public_key,
                    &Version::parse("0.1.0").unwrap(),
                    19045
                )
                .unwrap_err(),
                UpdateError::InvalidManifest,
                "unexpectedly accepted {url}"
            );
        }
    }

    #[test]
    fn rejects_invalid_hash_and_oversized_manifest() {
        let payload = b"synthetic";
        let (raw, signature, public_key) = signed_manifest(
            "0.2.0",
            19041,
            "https://github.com/Truwty/app/releases/download/v0.2.0/app.exe",
            payload,
        );
        let mut tampered = serde_json::from_slice::<serde_json::Value>(&raw).unwrap();
        tampered["exe_sha256"] = serde_json::Value::String("z".repeat(64));
        let raw_bad_hash = serde_json::to_vec(&tampered).unwrap();
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let bad_hash_signature = key.sign(&raw_bad_hash).to_bytes();
        assert_eq!(
            verify_and_parse_manifest(
                &raw_bad_hash,
                &bad_hash_signature,
                &public_key,
                &Version::parse("0.1.0").unwrap(),
                19045
            )
            .unwrap_err(),
            UpdateError::InvalidManifest
        );

        let oversized = vec![b'x'; MAX_MANIFEST_BYTES + 1];
        assert_eq!(
            verify_and_parse_manifest(
                &oversized,
                &signature,
                &public_key,
                &Version::parse("0.1.0").unwrap(),
                19045
            )
            .unwrap_err(),
            UpdateError::ManifestTooLarge
        );
    }

    #[test]
    fn rejects_payload_size_and_hash_mismatch() {
        let payload = b"synthetic";
        let (raw, signature, public_key) = signed_manifest(
            "0.2.0",
            19041,
            "https://github.com/Truwty/app/releases/download/v0.2.0/app.exe",
            payload,
        );
        let manifest = verify_and_parse_manifest(
            &raw,
            &signature,
            &public_key,
            &Version::parse("0.1.0").unwrap(),
            19045,
        )
        .unwrap();
        assert_eq!(
            verify_executable_payload(&manifest, b"bad").unwrap_err(),
            UpdateError::PayloadMismatch
        );
    }
}
