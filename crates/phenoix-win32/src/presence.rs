#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! User-configured Discord Rich Presence over the local Discord IPC named pipe.
//! This module never reads Discord tokens or Roblox cookies and never sends server links.

use std::{
    marker::PhantomData,
    rc::Rc,
    thread,
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use thiserror::Error;
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, INVALID_HANDLE_VALUE},
    Storage::FileSystem::{CreateFileW, FILE_ATTRIBUTE_NORMAL, OPEN_EXISTING, ReadFile, WriteFile},
    System::{
        Pipes::{PIPE_NOWAIT, SetNamedPipeHandleState},
        Threading::GetCurrentProcessId,
    },
};

const MAX_PACKET_BYTES: usize = 64 * 1024;
const MAX_FIELD_CHARS: usize = 128;
const ERROR_NO_DATA_CODE: u32 = 232;
const IO_TIMEOUT: Duration = Duration::from_secs(2);

#[derive(Debug, Error)]
pub enum PresenceError {
    #[error("Discord application ID must contain 17 to 20 digits")]
    InvalidApplicationId,
    #[error("Discord desktop IPC was not found; start the Discord desktop app first")]
    DiscordUnavailable,
    #[error("Discord local IPC operation {operation} failed (Win32 {code})")]
    Windows { operation: &'static str, code: u32 },
    #[error("Discord IPC frame was malformed or exceeded 64 KiB")]
    InvalidFrame,
    #[error("Discord rejected the Rich Presence request: {0}")]
    Rejected(String),
    #[error("Discord did not respond before the two-second deadline")]
    Timeout,
    #[error("activity text contains a URL or private-server identifier and was rejected")]
    UnsafeActivityContent,
}

pub struct DiscordPresenceSession {
    pipe: HANDLE,
    active: bool,
    application_id: String,
    // The session stays on the UI/message-loop thread; it is never moved to another thread.
    _thread_bound: PhantomData<Rc<()>>,
}

impl DiscordPresenceSession {
    /// Connects to a local Discord IPC endpoint and completes the RPC handshake.
    pub fn connect(application_id: &str) -> Result<Self, PresenceError> {
        if !is_valid_application_id(application_id) {
            return Err(PresenceError::InvalidApplicationId);
        }

        for index in 0..10 {
            let path = wide(&format!(r"\\?\pipe\discord-ipc-{index}"));
            // SAFETY: path is a live NUL-terminated string; null security attributes use
            // the current process token and only this local Discord pipe is opened.
            let pipe = unsafe {
                CreateFileW(
                    path.as_ptr(),
                    windows_sys::Win32::Foundation::GENERIC_READ
                        | windows_sys::Win32::Foundation::GENERIC_WRITE,
                    0,
                    std::ptr::null(),
                    OPEN_EXISTING,
                    FILE_ATTRIBUTE_NORMAL,
                    std::ptr::null_mut(),
                )
            };
            if pipe == INVALID_HANDLE_VALUE {
                continue;
            }

            let mut session = Self {
                pipe,
                active: false,
                application_id: application_id.to_owned(),
                _thread_bound: PhantomData,
            };

            let mut mode = PIPE_NOWAIT;
            // SAFETY: pipe is the owned client handle and has GENERIC_WRITE access.
            if unsafe {
                SetNamedPipeHandleState(session.pipe, &mut mode, std::ptr::null(), std::ptr::null())
            } == 0
            {
                continue;
            }

            let handshake = json!({
                "v": 1,
                "client_id": application_id,
            });
            session.write_packet(0, &handshake, IO_TIMEOUT)?;
            let (opcode, response) = session.read_packet(IO_TIMEOUT)?;
            if opcode != 1 || response.get("evt").and_then(Value::as_str) != Some("READY") {
                if response.get("evt").and_then(Value::as_str) == Some("ERROR") {
                    return Err(PresenceError::Rejected(
                        response
                            .pointer("/data/message")
                            .and_then(Value::as_str)
                            .unwrap_or("Discord rejected the handshake")
                            .to_owned(),
                    ));
                }
                continue;
            }

            return Ok(session);
        }

        Err(PresenceError::DiscordUnavailable)
    }

    /// Updates the Discord activity with already-redacted, user-approved fields.
    pub fn set_activity(
        &mut self,
        details: &str,
        state: Option<&str>,
    ) -> Result<(), PresenceError> {
        let activity = build_activity(details, state)?;
        self.send_command(
            "SET_ACTIVITY",
            json!({
                "pid": unsafe { GetCurrentProcessId() },
                "activity": activity,
            }),
        )?;
        self.active = true;
        Ok(())
    }

    /// Clears the current Rich Presence activity without closing the IPC session.
    pub fn clear_activity(&mut self) -> Result<(), PresenceError> {
        if !self.active {
            return Ok(());
        }
        self.send_command(
            "SET_ACTIVITY",
            json!({
                "pid": unsafe { GetCurrentProcessId() },
                "activity": Value::Null,
            }),
        )?;
        self.active = false;
        Ok(())
    }

    pub fn application_id(&self) -> &str {
        &self.application_id
    }

    fn send_command(&mut self, command: &str, args: Value) -> Result<(), PresenceError> {
        let nonce = Uuid::now_v7().to_string();
        let payload = json!({
            "cmd": command,
            "args": args,
            "nonce": nonce,
        });
        self.write_packet(1, &payload, IO_TIMEOUT)?;

        let (opcode, response) = self.read_packet(IO_TIMEOUT)?;
        if opcode != 1 {
            return Err(PresenceError::InvalidFrame);
        }
        if response.get("evt").and_then(Value::as_str) == Some("ERROR") {
            return Err(PresenceError::Rejected(
                response
                    .pointer("/data/message")
                    .and_then(Value::as_str)
                    .unwrap_or("Discord rejected the presence update")
                    .to_owned(),
            ));
        }
        if response.get("nonce").and_then(Value::as_str) != Some(nonce.as_str()) {
            return Err(PresenceError::InvalidFrame);
        }
        Ok(())
    }

    fn write_packet(
        &mut self,
        opcode: u32,
        payload: &Value,
        timeout: Duration,
    ) -> Result<(), PresenceError> {
        let json = serde_json::to_vec(payload).map_err(|_| PresenceError::InvalidFrame)?;
        if json.is_empty() || json.len() > MAX_PACKET_BYTES {
            return Err(PresenceError::InvalidFrame);
        }
        let mut packet = Vec::with_capacity(json.len() + 8);
        packet.extend_from_slice(&opcode.to_le_bytes());
        packet.extend_from_slice(&(json.len() as u32).to_le_bytes());
        packet.extend_from_slice(&json);

        let deadline = Instant::now() + timeout;
        let mut offset = 0usize;
        while offset < packet.len() {
            let mut written = 0u32;
            // SAFETY: packet slice is valid until WriteFile returns.
            if unsafe {
                WriteFile(
                    self.pipe,
                    packet[offset..].as_ptr(),
                    (packet.len() - offset) as u32,
                    &mut written,
                    std::ptr::null_mut(),
                )
            } == 0
            {
                // SAFETY: GetLastError immediately follows WriteFile.
                let code = unsafe { GetLastError() };
                if code == ERROR_NO_DATA_CODE && Instant::now() < deadline {
                    thread::sleep(Duration::from_millis(5));
                    continue;
                }
                return Err(PresenceError::Windows {
                    operation: "WriteFile(Discord IPC)",
                    code,
                });
            }
            if written == 0 {
                if Instant::now() >= deadline {
                    return Err(PresenceError::Timeout);
                }
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            offset += written as usize;
            if Instant::now() >= deadline && offset < packet.len() {
                return Err(PresenceError::Timeout);
            }
        }
        Ok(())
    }

    fn read_packet(&mut self, timeout: Duration) -> Result<(u32, Value), PresenceError> {
        let deadline = Instant::now() + timeout;
        let mut header = [0u8; 8];
        read_exact_timeout(self.pipe, &mut header, deadline)?;
        let opcode = u32::from_le_bytes(
            header[..4]
                .try_into()
                .map_err(|_| PresenceError::InvalidFrame)?,
        );
        let length = u32::from_le_bytes(
            header[4..]
                .try_into()
                .map_err(|_| PresenceError::InvalidFrame)?,
        ) as usize;
        if length == 0 || length > MAX_PACKET_BYTES {
            return Err(PresenceError::InvalidFrame);
        }
        let mut payload = vec![0u8; length];
        read_exact_timeout(self.pipe, &mut payload, deadline)?;
        let json = serde_json::from_slice(&payload).map_err(|_| PresenceError::InvalidFrame)?;
        Ok((opcode, json))
    }
}

impl Drop for DiscordPresenceSession {
    fn drop(&mut self) {
        if self.active {
            let nonce = Uuid::now_v7().to_string();
            let payload = json!({
                "cmd": "SET_ACTIVITY",
                "args": {
                    "pid": unsafe { GetCurrentProcessId() },
                    "activity": Value::Null,
                },
                "nonce": nonce,
            });
            let _ = self.write_packet(1, &payload, Duration::from_millis(200));
        }
        // SAFETY: pipe is the owned handle returned by CreateFileW.
        unsafe { CloseHandle(self.pipe) };
    }
}

fn build_activity(details: &str, state: Option<&str>) -> Result<Value, PresenceError> {
    let details = sanitize_field(details)?;
    if details.is_empty() {
        return Err(PresenceError::InvalidFrame);
    }

    let mut activity = json!({ "type": 0, "details": details });
    if let Some(state) = state {
        let state = sanitize_field(state)?;
        if !state.is_empty() {
            activity["state"] = Value::String(state);
        }
    }
    Ok(activity)
}

fn sanitize_field(value: &str) -> Result<String, PresenceError> {
    if contains_forbidden_link(value) {
        return Err(PresenceError::UnsafeActivityContent);
    }
    let sanitized = value
        .chars()
        .filter(|character| !character.is_control())
        .take(MAX_FIELD_CHARS)
        .collect::<String>();
    Ok(sanitized.trim().to_owned())
}

pub fn is_valid_application_id(value: &str) -> bool {
    (17..=20).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

fn contains_forbidden_link(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    let known_link_marker = [
        "http://",
        "https://",
        "www.",
        "roblox.com",
        "roblox://",
        "privateserver",
        "private-server",
        "private server",
        "?",
        "&",
    ]
    .iter()
    .any(|needle| lower.contains(needle));

    let looks_like_server_code = value.split_whitespace().any(|token| {
        let compact = token
            .chars()
            .filter(|character| character.is_ascii_alphanumeric())
            .collect::<String>();
        compact.len() >= 24
            && compact.bytes().any(|byte| byte.is_ascii_alphabetic())
            && compact.bytes().any(|byte| byte.is_ascii_digit())
    });

    known_link_marker || looks_like_server_code
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_exact_timeout(
    pipe: HANDLE,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<(), PresenceError> {
    let mut offset = 0usize;
    while offset < buffer.len() {
        let mut read = 0u32;
        // SAFETY: remaining buffer is writable and its size is passed to ReadFile.
        if unsafe {
            ReadFile(
                pipe,
                buffer[offset..].as_mut_ptr(),
                (buffer.len() - offset) as u32,
                &mut read,
                std::ptr::null_mut(),
            )
        } == 0
        {
            // SAFETY: GetLastError immediately follows ReadFile.
            let code = unsafe { GetLastError() };
            if code == ERROR_NO_DATA_CODE && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            if Instant::now() >= deadline {
                return Err(PresenceError::Timeout);
            }
            return Err(PresenceError::Windows {
                operation: "ReadFile(Discord IPC)",
                code,
            });
        }
        if read == 0 {
            return Err(PresenceError::Timeout);
        }
        offset += read as usize;
        if Instant::now() >= deadline && offset < buffer.len() {
            return Err(PresenceError::Timeout);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_only_numeric_discord_application_ids() {
        assert!(is_valid_application_id("12345678901234567"));
        assert!(is_valid_application_id("12345678901234567890"));
        assert!(!is_valid_application_id("1234567890123456"));
        assert!(!is_valid_application_id("123456789012345678901"));
        assert!(!is_valid_application_id("1234567890123456x"));
        assert!(!is_valid_application_id(""));
    }

    #[test]
    fn presence_fields_are_control_free_and_length_bounded() {
        let details = "Playing Roblox".to_owned() + &"\n".repeat(2) + &"x".repeat(160);
        let activity = build_activity(&details, Some("User: @Tester")).unwrap();
        let rendered = activity["details"].as_str().unwrap();
        assert!(rendered.len() <= MAX_FIELD_CHARS);
        assert!(!rendered.contains('\n'));
        assert_eq!(activity["state"].as_str(), Some("User: @Tester"));
        assert!(build_activity("", None).is_err());
    }

    #[test]
    fn rejects_user_supplied_urls_and_private_server_values() {
        for value in [
            "https://example.com",
            "www.example.com",
            "roblox.com/share?code=secret",
            "PrivateServerLinkCode=secret",
            "private server link",
            "ABCDEF1234567890ABCDEF1234567890",
        ] {
            assert_eq!(
                build_activity(value, None).unwrap_err().to_string(),
                PresenceError::UnsafeActivityContent.to_string()
            );
        }
    }

    #[test]
    fn presence_payload_never_has_a_server_link_property() {
        let activity = build_activity("Playing Roblox", Some("Experience ID: 123")).unwrap();
        assert_eq!(activity.get("type").and_then(Value::as_u64), Some(0));
        assert!(activity.get("server_link").is_none());
        assert!(activity.get("url").is_none());
    }
}
