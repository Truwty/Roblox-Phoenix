#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Safe wrappers around Windows' registered URI handler for the official Roblox application.
//! This module does not inspect Roblox files, process memory, cookies or authentication state.

use std::{
    ffi::OsStr,
    iter::once,
    os::windows::ffi::OsStrExt,
    ptr::{null, null_mut},
};
use thiserror::Error;
use windows_sys::Win32::{
    Foundation::GetLastError,
    UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL},
};

#[derive(Debug, Error)]
pub enum UriLaunchError {
    #[error("only the official Roblox URI handlers and Roblox website are permitted")]
    UnsupportedUri,
    #[error("Windows could not open the official Roblox URI (ShellExecute result {code})")]
    ShellExecute { code: isize },
}

fn is_supported_uri(uri: &str) -> bool {
    if uri == "roblox-player:1+launchmode:app"
        || uri.starts_with("https://www.roblox.com/")
        || (uri.starts_with("https://apis.roblox.com/oauth/v1/authorize?")
            && !uri.chars().any(char::is_control))
        || uri == "ms-settings:apps-volume"
    {
        return true;
    }

    uri.strip_prefix("roblox://placeId=").is_some_and(|value| {
        !value.is_empty()
            && value.bytes().all(|byte| byte.is_ascii_digit())
            && value.parse::<u64>().is_ok_and(|place_id| place_id > 0)
    })
}

fn to_wide(value: &OsStr) -> Vec<u16> {
    value.encode_wide().chain(once(0)).collect()
}

/// Opens a supported URI using the Windows registered handler.
pub fn open_supported_uri(uri: &str) -> Result<(), UriLaunchError> {
    let supported = is_supported_uri(uri);
    if !supported {
        return Err(UriLaunchError::UnsupportedUri);
    }

    let verb = to_wide(OsStr::new("open"));
    let target = to_wide(OsStr::new(uri));
    // SAFETY: all UTF-16 strings are NUL terminated and remain alive for the call.
    let result = unsafe {
        ShellExecuteW(
            null_mut(),
            verb.as_ptr(),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    let code = result as isize;
    if code <= 32 {
        let last_error = unsafe { GetLastError() } as isize;
        return Err(UriLaunchError::ShellExecute {
            code: if last_error > 0 { last_error } else { code },
        });
    }
    Ok(())
}

/// Starts or focuses the official Roblox desktop application through its own protocol handler.
pub fn open_official_client() -> Result<(), UriLaunchError> {
    open_supported_uri("roblox-player:1+launchmode:app")
}

/// Opens an experience via Roblox's registered universal deep link.
/// Only a numeric public place ID is accepted; no private-server codes are handled.
pub fn open_place(place_id: u64) -> Result<(), UriLaunchError> {
    if place_id == 0 {
        return Err(UriLaunchError::UnsupportedUri);
    }
    let direct_uri = format!("roblox://placeId={place_id}");
    match open_supported_uri(&direct_uri) {
        Ok(()) => Ok(()),
        Err(_) => {
            // Roblox marks public deep links as deprecated; the public experience page is
            // a browser fallback if the registered direct-to-app handler is unavailable.
            let web_url = format!("https://www.roblox.com/games/{place_id}");
            open_supported_uri(&web_url)
        }
    }
}

/// Opens the official Roblox home page in the default browser.
pub fn open_roblox_home() -> Result<(), UriLaunchError> {
    open_supported_uri("https://www.roblox.com/home")
}

/// Opens the Windows per-app volume settings page. Phenoix does not change mixer values itself.
pub fn open_app_volume_settings() -> Result<(), UriLaunchError> {
    open_supported_uri("ms-settings:apps-volume")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn uri_allowlist_rejects_arbitrary_protocols() {
        assert!(matches!(
            open_supported_uri("https://example.com"),
            Err(UriLaunchError::UnsupportedUri)
        ));
        assert!(matches!(
            open_supported_uri("file:///C:/Windows/win.ini"),
            Err(UriLaunchError::UnsupportedUri)
        ));
    }

    #[test]
    fn official_roblox_uri_allowlist_accepts_only_expected_prefixes() {
        assert!(is_supported_uri("roblox://placeId=1818"));
        assert!(is_supported_uri("roblox-player:1+launchmode:app"));
        assert!(is_supported_uri("https://www.roblox.com/games/1818"));
        assert!(is_supported_uri(
            "https://apis.roblox.com/oauth/v1/authorize?client_id=123&state=abc"
        ));
        assert!(!is_supported_uri(
            "https://apis.roblox.com/oauth/v1/token?client_id=123"
        ));
        assert!(!is_supported_uri(
            "https://apis.roblox.com.evil.example/oauth/v1/authorize?client_id=123"
        ));
        assert!(!is_supported_uri("roblox://placeId=1818.evil"));
        assert!(!is_supported_uri("https://www.roblox.com.evil.example/"));
        assert!(!is_supported_uri("file:///C:/Windows/win.ini"));
    }

    #[test]
    fn zero_place_id_is_rejected() {
        assert!(matches!(open_place(0), Err(UriLaunchError::UnsupportedUri)));
    }
}

