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
pub const MAX_EXECUTABLE_BYTES: u64 = 80 * 1024 * 1024;
pub const MAX_RELEASE_NOTES_BYTES: usize = 8 * 1024;
pub const MAX_REDIRECTS: u32 = 5;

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
    #[error("release download failed")]
    DownloadFailure,
    #[error("release download redirect is malformed or outside the allowlist")]
    UnsafeRedirect,
    #[error("release download exceeded the redirect limit")]
    RedirectLimit,
    #[error("staging destination already exists or is not a file path")]
    InvalidDestination,
    #[error("could not create or write the staging file")]
    FilesystemFailure,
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
    if payload.len() as u64 != manifest.exe_size || sha256_hex(payload) != manifest.exe_sha256 {
        return Err(UpdateError::PayloadMismatch);
    }
    Ok(())
}

/// Computes the lowercase SHA-256 hex digest of an executable payload.
pub fn sha256_hex(payload: &[u8]) -> String {
    digest_hex(&Sha256::digest(payload))
}

/// Downloads a signed release executable to a new staging file.
///
/// Signature validation is repeated here so this entry point cannot accidentally be called
/// with a manifest deserialized from an untrusted source. Redirects are followed manually,
/// and every hop must remain HTTPS on the fixed GitHub release-host allowlist.
pub fn download_signed_executable(
    raw_manifest: &[u8],
    signature_bytes: &[u8; 64],
    public_key_bytes: &[u8; 32],
    current_version: &Version,
    current_os_build: u32,
    destination: &std::path::Path,
) -> Result<std::path::PathBuf, UpdateError> {
    let manifest = verify_and_parse_manifest(
        raw_manifest,
        signature_bytes,
        public_key_bytes,
        current_version,
        current_os_build,
    )?;
    download_verified_payload(&manifest, destination)
}

fn download_verified_payload(
    manifest: &UpdateManifest,
    destination: &std::path::Path,
) -> Result<std::path::PathBuf, UpdateError> {
    use std::{
        fs::{self, OpenOptions},
        io::{Read, Write},
        time::Duration,
    };
    use ureq::Agent;

    if !is_allowed_release_url(&manifest.download_url) {
        return Err(UpdateError::InvalidManifest);
    }
    if manifest.exe_size == 0 || manifest.exe_size > MAX_EXECUTABLE_BYTES {
        return Err(UpdateError::ExecutableTooLarge);
    }

    let file_name = destination
        .file_name()
        .filter(|name| !name.is_empty())
        .ok_or(UpdateError::InvalidDestination)?;
    let requested_parent = destination
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    fs::create_dir_all(requested_parent).map_err(|_| UpdateError::FilesystemFailure)?;
    let parent = fs::canonicalize(requested_parent).map_err(|_| UpdateError::FilesystemFailure)?;
    let target = parent.join(file_name);
    let part = parent.join(format!(
        "{}.phenoix-download.part",
        file_name.to_string_lossy()
    ));

    if fs::symlink_metadata(&target).is_ok() || fs::symlink_metadata(&part).is_ok() {
        return Err(UpdateError::InvalidDestination);
    }

    let result = (|| {
        let config = Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .max_redirects(0)
            .user_agent("RobloxPhenoix-Updater/0.1.0")
            .timeout_global(Some(Duration::from_secs(600)))
            .timeout_connect(Some(Duration::from_secs(20)))
            .build();
        let agent = Agent::new_with_config(config);
        let final_response = request_release_payload(&agent, &manifest.download_url)?;

        if let Some(content_length) = final_response.body().content_length() {
            if content_length > MAX_EXECUTABLE_BYTES {
                return Err(UpdateError::ExecutableTooLarge);
            }
            if content_length != manifest.exe_size {
                return Err(UpdateError::PayloadMismatch);
            }
        }

        let body_limit = manifest
            .exe_size
            .checked_add(1)
            .ok_or(UpdateError::ExecutableTooLarge)?;
        let (_, body) = final_response.into_parts();
        let mut reader = body.into_with_config().limit(body_limit).reader();

        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&part)
            .map_err(|_| UpdateError::FilesystemFailure)?;
        let mut hasher = Sha256::new();
        let mut total = 0u64;
        let mut buffer = [0u8; 64 * 1024];

        loop {
            let read = reader
                .read(&mut buffer)
                .map_err(|_| UpdateError::DownloadFailure)?;
            if read == 0 {
                break;
            }
            total = total
                .checked_add(read as u64)
                .ok_or(UpdateError::ExecutableTooLarge)?;
            if total > manifest.exe_size || total > MAX_EXECUTABLE_BYTES {
                return Err(UpdateError::ExecutableTooLarge);
            }
            output
                .write_all(&buffer[..read])
                .map_err(|_| UpdateError::FilesystemFailure)?;
            hasher.update(&buffer[..read]);
        }

        if total != manifest.exe_size {
            return Err(UpdateError::PayloadMismatch);
        }
        if digest_hex(hasher.finalize().as_slice()) != manifest.exe_sha256 {
            return Err(UpdateError::PayloadMismatch);
        }

        output
            .sync_all()
            .map_err(|_| UpdateError::FilesystemFailure)?;
        drop(output);
        fs::rename(&part, &target).map_err(|_| UpdateError::FilesystemFailure)?;
        Ok(target.clone())
    })();

    if result.is_err() {
        let _ = fs::remove_file(&part);
    }
    result
}

fn request_release_payload(
    agent: &ureq::Agent,
    starting_url: &Url,
) -> Result<ureq::http::Response<ureq::Body>, UpdateError> {
    let mut current = starting_url.clone();

    for redirects_followed in 0..=MAX_REDIRECTS {
        if !is_allowed_release_url(&current) {
            return Err(UpdateError::UnsafeRedirect);
        }

        let response = agent
            .get(current.as_str())
            .call()
            .map_err(|_| UpdateError::DownloadFailure)?;
        let status = response.status().as_u16();

        if is_redirect_status(status) {
            if redirects_followed == MAX_REDIRECTS {
                return Err(UpdateError::RedirectLimit);
            }
            let location = response
                .headers()
                .get("Location")
                .and_then(|value| value.to_str().ok())
                .ok_or(UpdateError::UnsafeRedirect)?;
            current = current
                .join(location)
                .map_err(|_| UpdateError::UnsafeRedirect)?;
            if !is_allowed_release_url(&current) {
                return Err(UpdateError::UnsafeRedirect);
            }
            continue;
        }

        if status != 200 {
            return Err(UpdateError::DownloadFailure);
        }
        return Ok(response);
    }

    Err(UpdateError::RedirectLimit)
}

fn is_redirect_status(status: u16) -> bool {
    matches!(status, 301 | 302 | 303 | 307 | 308)
}

fn digest_hex(digest: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut output = String::with_capacity(digest.len() * 2);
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
    fn accepts_only_supported_redirect_statuses() {
        assert!(is_redirect_status(301));
        assert!(is_redirect_status(302));
        assert!(is_redirect_status(303));
        assert!(is_redirect_status(307));
        assert!(is_redirect_status(308));
        assert!(!is_redirect_status(200));
        assert!(!is_redirect_status(404));
    }

    #[test]
    fn redirect_targets_are_resolved_then_revalidated_against_the_allowlist() {
        let current =
            Url::parse("https://github.com/Truwty/Roblox-Phoenix/releases/download/v0.2.0/app.exe")
                .unwrap();
        let safe = current
            .join("https://release-assets.githubusercontent.com/download/app")
            .unwrap();
        assert!(is_allowed_release_url(&safe));

        let unsafe_target = current.join("https://example.evil/app.exe").unwrap();
        assert!(!is_allowed_release_url(&unsafe_target));

        let relative = current.join("../redirected.exe").unwrap();
        assert!(is_allowed_release_url(&relative));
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
    fn rejects_executables_over_the_configured_size_limit() {
        let payload = b"synthetic";
        let (raw, _signature, public_key) = signed_manifest(
            "0.2.0",
            19041,
            "https://github.com/Truwty/app/releases/download/v0.2.0/app.exe",
            payload,
        );
        let mut manifest = serde_json::from_slice::<serde_json::Value>(&raw).unwrap();
        manifest["exe_size"] = serde_json::Value::from(MAX_EXECUTABLE_BYTES + 1);
        let raw = serde_json::to_vec(&manifest).unwrap();
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let signature = key.sign(&raw).to_bytes();

        assert_eq!(
            verify_and_parse_manifest(
                &raw,
                &signature,
                &public_key,
                &Version::parse("0.1.0").unwrap(),
                19045
            )
            .unwrap_err(),
            UpdateError::ExecutableTooLarge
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
