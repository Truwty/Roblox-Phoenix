#![forbid(unsafe_code)]

//! Roblox OAuth 2.0 authorization-code flow for a native public client.
//! Passwords, browser cookies and .ROBLOSECURITY are never read. Only the refresh
//! token is persisted, encrypted with current-user Windows DPAPI.

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use phenoix_vault::SecretBox;
#[cfg(windows)]
use phenoix_vault::{DpapiFileVault, SecretVault};
use sha2::{Digest, Sha256};
use std::{
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    sync::mpsc::Sender,
    thread,
    time::{Duration, Instant},
};
use ureq::Agent;
use url::Url;
use uuid::Uuid;

const AUTHORIZE_ENDPOINT: &str = "https://apis.roblox.com/oauth/v1/authorize";
const TOKEN_ENDPOINT: &str = "https://apis.roblox.com/oauth/v1/token";
const USERINFO_ENDPOINT: &str = "https://apis.roblox.com/oauth/v1/userinfo";
const REDIRECT_URI: &str = "http://localhost:3000/oauth/callback";
const CALLBACK_PORT: u16 = 3000;
const CALLBACK_TIMEOUT: Duration = Duration::from_secs(180);
const REQUEST_TIMEOUT: Duration = Duration::from_secs(15);
const RESPONSE_LIMIT: u64 = 1024 * 1024;

pub struct RobloxIdentity {
    pub user_id: u64,
    pub username: String,
    pub display_name: String,
    pub refresh_token: SecretBox,
}

pub fn validate_client_id(value: &str) -> bool {
    let value = value.trim();
    (1..=64).contains(&value.len()) && value.bytes().all(|byte| byte.is_ascii_digit())
}

pub fn begin_login(
    client_id: String,
    sender: Sender<Result<RobloxIdentity, String>>,
) -> Result<(), String> {
    if !validate_client_id(&client_id) {
        return Err("Enter the numeric Roblox OAuth Client ID first.".to_owned());
    }

    thread::Builder::new()
        .name("phoinex-roblox-oauth".to_owned())
        .spawn(move || {
            let result = login_flow(&client_id);
            let _ = sender.send(result);
        })
        .map_err(|_| "Could not start the Roblox sign-in worker.".to_owned())?;
    Ok(())
}

pub fn begin_refresh(
    client_id: String,
    data_dir: std::path::PathBuf,
    user_id: u64,
    refresh_token: SecretBox,
    sender: Sender<Result<RobloxIdentity, String>>,
) -> Result<(), String> {
    if !validate_client_id(&client_id) {
        return Err("Save the numeric Roblox OAuth Client ID first.".to_owned());
    }

    thread::Builder::new()
        .name("phoinex-roblox-refresh".to_owned())
        .spawn(move || {
            let result = refresh_flow(&client_id, &data_dir, user_id, refresh_token);
            let _ = sender.send(result);
        })
        .map_err(|_| "Could not start the Roblox link refresh.".to_owned())?;
    Ok(())
}

fn agent() -> Agent {
    let config = Agent::config_builder()
        .https_only(true)
        .max_redirects(0)
        .user_agent("RobloxPhoinex/1.2 (+https://github.com/Truwty/Roblox-Phoenix)")
        .timeout_global(Some(REQUEST_TIMEOUT))
        .timeout_connect(Some(REQUEST_TIMEOUT))
        .build();
    Agent::new_with_config(config)
}

fn login_flow(client_id: &str) -> Result<RobloxIdentity, String> {
    let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = Uuid::new_v4().to_string();

    // Bind before opening the browser so the callback cannot race listener startup.
    let listener = TcpListener::bind(("localhost", CALLBACK_PORT))
        .map_err(|_| "The local sign-in callback port is unavailable. Close another Phoinex sign-in window and retry.".to_owned())?;
    listener
        .set_nonblocking(true)
        .map_err(|_| "Could not configure the local sign-in callback.".to_owned())?;

    let mut authorization_url =
        Url::parse(AUTHORIZE_ENDPOINT).map_err(|_| "Roblox sign-in URL is invalid.".to_owned())?;
    authorization_url
        .query_pairs_mut()
        .append_pair("client_id", client_id)
        .append_pair("redirect_uri", REDIRECT_URI)
        .append_pair("scope", "openid profile")
        .append_pair("response_type", "code")
        .append_pair("code_challenge", &challenge)
        .append_pair("code_challenge_method", "S256")
        .append_pair("state", &state)
        .append_pair("prompt", "select_account");

    #[cfg(windows)]
    phenoix_win32::launcher::open_supported_uri(authorization_url.as_str())
        .map_err(|_| "Windows could not open the official Roblox sign-in page.".to_owned())?;
    #[cfg(not(windows))]
    return Err("Roblox desktop sign-in is available in Windows builds.".to_owned());

    let code = wait_for_callback(&listener, &state)?;
    exchange_code(client_id, &code, &verifier)
}

fn wait_for_callback(listener: &TcpListener, expected_state: &str) -> Result<String, String> {
    let deadline = Instant::now() + CALLBACK_TIMEOUT;
    while Instant::now() < deadline {
        match listener.accept() {
            Ok((mut stream, _address)) => {
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .map_err(|_| "Could not read the Roblox sign-in callback.".to_owned())?;
                stream
                    .set_write_timeout(Some(Duration::from_secs(3)))
                    .map_err(|_| "Could not respond to the Roblox sign-in callback.".to_owned())?;

                let request_target = match read_request_target(&mut stream) {
                    Ok(target) => target,
                    Err(_) => {
                        write_callback_page(&mut stream, false);
                        continue;
                    }
                };
                let callback_url =
                    Url::parse(&format!("http://localhost:{CALLBACK_PORT}{request_target}"))
                        .map_err(|_| "Roblox returned an invalid sign-in callback.".to_owned())?;
                if callback_url.path() != "/oauth/callback" {
                    write_callback_page(&mut stream, false);
                    continue;
                }

                let mut received_state = None;
                let mut code = None;
                let mut oauth_error = None;
                let mut oauth_error_description = None;
                for (key, value) in callback_url.query_pairs() {
                    match key.as_ref() {
                        "state" => received_state = Some(value.into_owned()),
                        "code" => code = Some(value.into_owned()),
                        "error" => oauth_error = Some(value.into_owned()),
                        "error_description" => {
                            oauth_error_description = Some(value.into_owned())
                        }
                        _ => {}
                    }
                }

                if received_state.as_deref() != Some(expected_state) {
                    write_callback_page(&mut stream, false);
                    return Err(
                        "The Roblox sign-in response could not be verified. Please try again."
                            .to_owned(),
                    );
                }
                if let Some(error) = oauth_error {
                    write_callback_page(&mut stream, false);
                    let description = oauth_error_description
                        .filter(|value| !value.is_empty() && value.len() <= 512);
                    let message = match description {
                        Some(description) => {
                            format!("Roblox sign-in failed ({error}): {description}")
                        }
                        None => format!("Roblox sign-in failed ({error})."),
                    };
                    return Err(message);
                }
                let code = code.filter(|value| !value.is_empty() && value.len() <= 4096);
                let Some(code) = code else {
                    write_callback_page(&mut stream, false);
                    return Err("Roblox did not return an authorisation code.".to_owned());
                };

                write_callback_page(&mut stream, true);
                return Ok(code);
            }
            Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(40));
            }
            Err(_) => return Err("The local Roblox sign-in callback failed.".to_owned()),
        }
    }
    Err("Roblox sign-in timed out. Open Accounts and try again.".to_owned())
}

fn read_request_target(stream: &mut TcpStream) -> Result<String, String> {
    let mut reader = BufReader::new(stream);
    let mut request_line = String::new();
    reader
        .read_line(&mut request_line)
        .map_err(|_| "Could not read the Roblox sign-in callback.".to_owned())?;
    if request_line.len() > 8192 {
        return Err("The Roblox sign-in callback was too large.".to_owned());
    }

    let mut parts = request_line.split_whitespace();
    let method = parts.next().unwrap_or_default();
    let target = parts.next().unwrap_or_default();
    if method != "GET" || !target.starts_with('/') || target.len() > 4096 {
        return Err("The Roblox sign-in callback had an invalid request.".to_owned());
    }

    let mut total_header_bytes = request_line.len();
    loop {
        let mut header = String::new();
        let read = reader
            .read_line(&mut header)
            .map_err(|_| "Could not read the Roblox sign-in callback headers.".to_owned())?;
        total_header_bytes += read;
        if total_header_bytes > 8192 {
            return Err("The Roblox sign-in callback headers were too large.".to_owned());
        }
        if read == 0 || header == "\r\n" || header == "\n" {
            break;
        }
    }
    Ok(target.to_owned())
}

fn write_callback_page(stream: &mut TcpStream, success: bool) {
    let (title, message) = if success {
        (
            "Phoinex sign-in complete",
            "You can close this browser tab and return to Phoinex.",
        )
    } else {
        (
            "Phoinex sign-in not completed",
            "Return to Phoinex and try signing in again.",
        )
    };
    let body = format!(
        "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width\"><title>{title}</title><style>body{{margin:0;background:#0b0908;color:#f8f1e5;font:16px Segoe UI,Arial,sans-serif;display:grid;place-items:center;min-height:100vh}}main{{max-width:520px;margin:24px;padding:32px;background:#19120e;border:1px solid #5a3a20;border-radius:16px}}h1{{color:#f6b345}}p{{color:#c4ad98}}</style></head><body><main><h1>{title}</h1><p>{message}</p></main></body></html>"
    );
    let response = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n{}",
        body.len(),
        body
    );
    let _ = stream.write_all(response.as_bytes());
    let _ = stream.flush();
}

fn exchange_code(client_id: &str, code: &str, verifier: &str) -> Result<RobloxIdentity, String> {
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.append_pair("grant_type", "authorization_code")
        .append_pair("client_id", client_id)
        .append_pair("code", code)
        .append_pair("code_verifier", verifier)
        .append_pair("redirect_uri", REDIRECT_URI);
    let response = agent()
        .post(TOKEN_ENDPOINT)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .send(form.finish().as_bytes())
        .map_err(|_| "Roblox could not exchange the sign-in code. Check the OAuth app settings and try again.".to_owned())?;

    let (_, body) = response.into_parts();
    let mut reader = body.into_with_config().limit(RESPONSE_LIMIT).reader();
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|_| "Roblox's sign-in response could not be read.".to_owned())?;
    let payload: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Roblox returned an invalid sign-in response.".to_owned())?;
    let access = payload
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Roblox did not issue an access token. Check the OAuth scopes.".to_owned()
        })?;
    let refresh = payload
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Roblox did not issue a refresh token.".to_owned())?;

    let access_token = SecretBox::new(access.as_bytes().to_vec());
    let refresh_token = SecretBox::new(refresh.as_bytes().to_vec());
    identity_from_access_token(access_token, refresh_token)
}

fn refresh_flow(
    client_id: &str,
    data_dir: &Path,
    user_id: u64,
    refresh_token: SecretBox,
) -> Result<RobloxIdentity, String> {
    let refresh_value = std::str::from_utf8(refresh_token.expose())
        .map_err(|_| "The saved Roblox link is invalid. Sign in again.".to_owned())?;
    let mut form = url::form_urlencoded::Serializer::new(String::new());
    form.append_pair("grant_type", "refresh_token")
        .append_pair("client_id", client_id)
        .append_pair("refresh_token", refresh_value);

    let response = agent()
        .post(TOKEN_ENDPOINT)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Accept", "application/json")
        .send(form.finish().as_bytes())
        .map_err(|_| {
            "Roblox could not refresh this account link. It may have been revoked; sign in again."
                .to_owned()
        })?;

    let (_, body) = response.into_parts();
    let mut reader = body.into_with_config().limit(RESPONSE_LIMIT).reader();
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|_| "Roblox's refresh response could not be read.".to_owned())?;
    let payload: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Roblox returned an invalid refresh response.".to_owned())?;
    let access = payload
        .get("access_token")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Roblox did not issue a refreshed access token. Sign in again.".to_owned()
        })?;
    let refresh = payload
        .get("refresh_token")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| "Roblox did not rotate the refresh token. Sign in again.".to_owned())?;

    let access_token = SecretBox::new(access.as_bytes().to_vec());
    let rotated_refresh_token = SecretBox::new(refresh.as_bytes().to_vec());
    // Roblox refresh tokens rotate on every successful use. Persist the new token
    // before calling userinfo so a temporary profile lookup failure cannot strand
    // the account with an already-consumed refresh token.
    store_refresh_token(data_dir, user_id, &rotated_refresh_token)?;
    identity_from_access_token(access_token, rotated_refresh_token)
}

fn identity_from_access_token(
    access_token: SecretBox,
    refresh_token: SecretBox,
) -> Result<RobloxIdentity, String> {
    let token = std::str::from_utf8(access_token.expose())
        .map_err(|_| "Roblox returned an invalid access token.".to_owned())?;
    let response = agent()
        .get(USERINFO_ENDPOINT)
        .header("Accept", "application/json")
        .header("Authorization", &format!("Bearer {token}"))
        .call()
        .map_err(|_| {
            "Roblox could not verify the authorised account. Try signing in again.".to_owned()
        })?;

    let (_, body) = response.into_parts();
    let mut reader = body.into_with_config().limit(RESPONSE_LIMIT).reader();
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .map_err(|_| "Roblox's account details could not be read.".to_owned())?;
    let payload: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Roblox returned invalid account details.".to_owned())?;

    let user_id = payload
        .get("sub")
        .and_then(serde_json::Value::as_str)
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|value| *value > 0)
        .ok_or_else(|| "Roblox did not return a valid account ID.".to_owned())?;
    let username = payload
        .get("preferred_username")
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            "Roblox did not return a username. Ensure the profile scope is enabled.".to_owned()
        })?
        .to_owned();
    let display_name = payload
        .get("name")
        .or_else(|| payload.get("nickname"))
        .and_then(serde_json::Value::as_str)
        .filter(|value| !value.is_empty())
        .unwrap_or(&username)
        .to_owned();

    Ok(RobloxIdentity {
        user_id,
        username,
        display_name,
        refresh_token,
    })
}

fn refresh_key(user_id: u64) -> String {
    format!("roblox-oauth-refresh-{user_id}")
}

#[cfg(windows)]
pub fn store_refresh_token(
    data_dir: &Path,
    user_id: u64,
    refresh_token: &SecretBox,
) -> Result<(), String> {
    let vault = DpapiFileVault::new(data_dir.join("oauth-vault"))
        .map_err(|_| "Windows could not open the encrypted account vault.".to_owned())?;
    vault
        .store(&refresh_key(user_id), refresh_token)
        .map_err(|_| "Windows could not protect the Roblox account link.".to_owned())
}

#[cfg(not(windows))]
pub fn store_refresh_token(
    _data_dir: &Path,
    _user_id: u64,
    _refresh_token: &SecretBox,
) -> Result<(), String> {
    Err("Encrypted Roblox account links are available on Windows.".to_owned())
}

#[cfg(windows)]
pub fn load_refresh_token(data_dir: &Path, user_id: u64) -> Result<SecretBox, String> {
    let vault = DpapiFileVault::new(data_dir.join("oauth-vault"))
        .map_err(|_| "Windows could not open the encrypted account vault.".to_owned())?;
    vault
        .retrieve(&refresh_key(user_id))
        .map_err(|_| "No saved OAuth link was found. Sign in with Roblox again.".to_owned())
}

#[cfg(not(windows))]
pub fn load_refresh_token(_data_dir: &Path, _user_id: u64) -> Result<SecretBox, String> {
    Err("Encrypted Roblox account links are available on Windows.".to_owned())
}

#[cfg(windows)]
pub fn delete_refresh_token(data_dir: &Path, user_id: u64) -> Result<(), String> {
    let vault_dir = data_dir.join("oauth-vault");
    let path = vault_dir.join(format!("{}.dpapi", refresh_key(user_id)));
    if !path.exists() {
        return Ok(());
    }
    let vault = DpapiFileVault::new(vault_dir)
        .map_err(|_| "Windows could not open the encrypted account vault.".to_owned())?;
    vault
        .delete(&refresh_key(user_id))
        .map_err(|_| "Windows could not remove the saved Roblox account link.".to_owned())
}

#[cfg(not(windows))]
pub fn delete_refresh_token(_data_dir: &Path, _user_id: u64) -> Result<(), String> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redirect_uri_matches_the_roblox_documented_localhost_callback() {
        assert_eq!(REDIRECT_URI, "http://localhost:3000/oauth/callback");
        assert_eq!(CALLBACK_PORT, 3000);
    }

    #[test]
    fn client_id_accepts_numeric_ids_only() {
        assert!(validate_client_id("123456789"));
        assert!(validate_client_id(" 123456789 "));
        assert!(!validate_client_id(""));
        assert!(!validate_client_id("123abc"));
        assert!(!validate_client_id("https://example.com"));
        assert!(!validate_client_id(&"1".repeat(65)));
    }

    #[test]
    fn pkce_verifier_is_long_enough_and_uses_only_unreserved_characters() {
        let verifier = format!("{}{}", Uuid::new_v4().simple(), Uuid::new_v4().simple());
        assert!((43..=128).contains(&verifier.len()));
        assert!(
            verifier
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-._~".contains(&byte))
        );
        assert_eq!(
            URL_SAFE_NO_PAD
                .encode(Sha256::digest(verifier.as_bytes()))
                .len(),
            43
        );
    }

    #[test]
    fn refresh_token_identifier_is_safe_for_vault_filename() {
        assert_eq!(refresh_key(123), "roblox-oauth-refresh-123");
    }
}
