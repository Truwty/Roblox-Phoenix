#![forbid(unsafe_code)]

//! Persistent, metadata-only Roblox account profiles.
//! Roblox passwords, cookies, access tokens and session state are never read or stored.

use phenoix_core::{AccountProfile, AuthState};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use thiserror::Error;
use url::Url;
use uuid::Uuid;

const DOCUMENT_VERSION: u32 = 1;

#[derive(Debug, Error)]
pub enum AccountStoreError {
    #[error("account profile already exists")]
    Duplicate,
    #[error("account profile was not found")]
    NotFound,
    #[error("username, display name or user ID is invalid")]
    InvalidProfile,
    #[error("account document version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("account data could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("account data is malformed")]
    Json(#[from] serde_json::Error),
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct AccountDocument {
    version: u32,
    profiles: BTreeMap<Uuid, AccountProfile>,
    active_profile_id: Option<Uuid>,
}

impl Default for AccountDocument {
    fn default() -> Self {
        Self {
            version: DOCUMENT_VERSION,
            profiles: BTreeMap::new(),
            active_profile_id: None,
        }
    }
}

/// A durable store for user-entered Roblox profile metadata.
pub struct AccountStore {
    path: PathBuf,
    document: AccountDocument,
}

impl AccountStore {
    /// Opens an existing account database or creates an empty in-memory document.
    /// A backup left by an interrupted replacement is recovered when the main file is missing.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, AccountStoreError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }

        let backup = backup_path(&path);
        if !path.exists() && backup.exists() {
            fs::rename(&backup, &path)?;
        }

        let document = if path.exists() {
            let bytes = fs::read(&path)?;
            let document: AccountDocument = serde_json::from_slice(&bytes)?;
            if document.version != DOCUMENT_VERSION {
                return Err(AccountStoreError::UnsupportedVersion(document.version));
            }
            document
        } else {
            AccountDocument::default()
        };

        let mut store = Self { path, document };
        store.reconcile_active_profile();
        Ok(store)
    }

    /// Returns the storage path without exposing any account credentials (none are stored).
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn active_profile_id(&self) -> Option<Uuid> {
        self.document.active_profile_id
    }

    pub fn active_profile(&self) -> Option<&AccountProfile> {
        self.document
            .active_profile_id
            .and_then(|id| self.document.profiles.get(&id))
    }

    pub fn get(&self, id: Uuid) -> Option<&AccountProfile> {
        self.document.profiles.get(&id)
    }

    /// Clones the small metadata records for safe use in UI iteration.
    pub fn list(&self) -> Vec<AccountProfile> {
        self.document.profiles.values().cloned().collect()
    }

    /// Adds and persists a profile from user-confirmed public metadata.
    pub fn add_profile(
        &mut self,
        username: &str,
        display_name: &str,
        user_id: u64,
    ) -> Result<Uuid, AccountStoreError> {
        let username = username.trim();
        let display_name = display_name.trim();
        let valid_username = (3..=20).contains(&username.len())
            && username
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_');
        let valid_display = !display_name.is_empty()
            && display_name.chars().count() <= 32
            && !display_name.chars().any(char::is_control);
        if !valid_username || !valid_display || user_id == 0 {
            return Err(AccountStoreError::InvalidProfile);
        }
        if self
            .document
            .profiles
            .values()
            .any(|p| p.user_id == user_id)
        {
            return Err(AccountStoreError::Duplicate);
        }

        let profile = AccountProfile::new(username.to_owned(), display_name.to_owned(), user_id);
        let id = profile.id;
        self.document.profiles.insert(id, profile);
        if self.document.active_profile_id.is_none() {
            self.document.active_profile_id = Some(id);
        }
        self.persist()?;
        Ok(id)
    }

    /// Links identity claims returned by Roblox's official OAuth userinfo endpoint.
    /// This persists profile metadata only; the OAuth refresh token is stored separately via DPAPI.
    pub fn link_verified_profile(
        &mut self,
        username: &str,
        display_name: &str,
        user_id: u64,
    ) -> Result<Uuid, AccountStoreError> {
        let username = username.trim();
        let display_name = display_name.trim();
        let valid_username = (3..=20).contains(&username.len())
            && username
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'_');
        let valid_display = !display_name.is_empty()
            && display_name.chars().count() <= 32
            && !display_name.chars().any(char::is_control);
        if !valid_username || !valid_display || user_id == 0 {
            return Err(AccountStoreError::InvalidProfile);
        }

        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let existing_id = self
            .document
            .profiles
            .values()
            .find(|profile| profile.user_id == user_id)
            .map(|profile| profile.id);
        let previous_profile = existing_id.and_then(|id| self.document.profiles.get(&id).cloned());
        let previous_active = self.document.active_profile_id;
        let id = if let Some(id) = existing_id {
            let profile = self
                .document
                .profiles
                .get_mut(&id)
                .expect("profile was found");
            profile.username = username.to_owned();
            profile.display_name = display_name.to_owned();
            profile.auth_state = AuthState::Linked {
                linked_at_unix: now,
            };
            id
        } else {
            let mut profile =
                AccountProfile::new(username.to_owned(), display_name.to_owned(), user_id);
            profile.auth_state = AuthState::Linked {
                linked_at_unix: now,
            };
            let id = profile.id;
            self.document.profiles.insert(id, profile);
            id
        };

        self.document.active_profile_id = Some(id);
        if let Err(error) = self.persist() {
            if let Some(previous_profile) = previous_profile {
                self.document.profiles.insert(id, previous_profile);
            } else {
                self.document.profiles.remove(&id);
            }
            self.document.active_profile_id = previous_active;
            return Err(error);
        }
        Ok(id)
    }

    pub fn set_active(&mut self, id: Uuid) -> Result<(), AccountStoreError> {
        if !self.document.profiles.contains_key(&id) {
            return Err(AccountStoreError::NotFound);
        }
        self.document.active_profile_id = Some(id);
        self.persist()
    }

    pub fn remove(&mut self, id: Uuid) -> Result<AccountProfile, AccountStoreError> {
        let removed = self
            .document
            .profiles
            .remove(&id)
            .ok_or(AccountStoreError::NotFound)?;
        if self.document.active_profile_id == Some(id) {
            self.document.active_profile_id = self.document.profiles.keys().next().copied();
        }
        self.persist()?;
        Ok(removed)
    }

    pub fn persist(&mut self) -> Result<(), AccountStoreError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(&self.document)?;
        let temporary = self.path.with_extension(format!("{}.tmp", Uuid::now_v7()));
        let backup = backup_path(&self.path);

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&temporary);
            return Err(AccountStoreError::Io(error));
        }
        drop(file);

        let had_previous = self.path.exists();
        if had_previous {
            let _ = fs::remove_file(&backup);
            fs::rename(&self.path, &backup)?;
        }
        if let Err(error) = fs::rename(&temporary, &self.path) {
            if had_previous {
                let _ = fs::rename(&backup, &self.path);
            }
            let _ = fs::remove_file(&temporary);
            return Err(AccountStoreError::Io(error));
        }
        if had_previous {
            let _ = fs::remove_file(backup);
        }
        Ok(())
    }

    fn reconcile_active_profile(&mut self) {
        let active_exists = self
            .document
            .active_profile_id
            .is_some_and(|id| self.document.profiles.contains_key(&id));
        if !active_exists {
            self.document.active_profile_id = self.document.profiles.keys().next().copied();
        }
    }
}

/// One saved public experience shortcut. It stores only a name and numeric place ID.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LaunchProfile {
    pub id: Uuid,
    pub name: String,
    pub place_id: u64,
    pub created_at_unix: i64,
    /// Last successful launch (Unix seconds); zero for older, never-launched entries.
    #[serde(default)]
    pub last_launched_at_unix: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct LaunchProfileDocument {
    version: u32,
    profiles: BTreeMap<Uuid, LaunchProfile>,
    active_profile_id: Option<Uuid>,
}

impl Default for LaunchProfileDocument {
    fn default() -> Self {
        Self {
            version: DOCUMENT_VERSION,
            profiles: BTreeMap::new(),
            active_profile_id: None,
        }
    }
}

#[derive(Debug, Error)]
pub enum LaunchProfileError {
    #[error("saved experience profile already exists")]
    Duplicate,
    #[error("saved experience profile was not found")]
    NotFound,
    #[error("name or public place ID is invalid")]
    InvalidProfile,
    #[error("launch profile document version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("launch profile data could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("launch profile data is malformed")]
    Json(#[from] serde_json::Error),
}

/// Persistent favourites for public experiences. Private-server access codes are not accepted.
pub struct LaunchProfileStore {
    path: PathBuf,
    document: LaunchProfileDocument,
}

impl LaunchProfileStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, LaunchProfileError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let backup = backup_path(&path);
        if !path.exists() && backup.exists() {
            fs::rename(&backup, &path)?;
        }
        let document = if path.exists() {
            let bytes = fs::read(&path)?;
            let document: LaunchProfileDocument = serde_json::from_slice(&bytes)?;
            if document.version != DOCUMENT_VERSION {
                return Err(LaunchProfileError::UnsupportedVersion(document.version));
            }
            document
        } else {
            LaunchProfileDocument::default()
        };
        let mut store = Self { path, document };
        store.reconcile_active();
        Ok(store)
    }

    pub fn active_profile_id(&self) -> Option<Uuid> {
        self.document.active_profile_id
    }

    pub fn active_profile(&self) -> Option<&LaunchProfile> {
        self.document
            .active_profile_id
            .and_then(|id| self.document.profiles.get(&id))
    }

    /// Shortcuts ordered by last successful launch, then creation time.
    pub fn list(&self) -> Vec<LaunchProfile> {
        let mut profiles = self.document.profiles.values().cloned().collect::<Vec<_>>();
        profiles.sort_by_key(|profile| {
            std::cmp::Reverse((
                profile.last_launched_at_unix > 0,
                profile.last_launched_at_unix,
                profile.created_at_unix,
            ))
        });
        profiles
    }

    /// Record a launch after the official launcher broker accepts the request.
    pub fn mark_launched(&mut self, id: Uuid) -> Result<(), LaunchProfileError> {
        let Some(profile) = self.document.profiles.get_mut(&id) else {
            return Err(LaunchProfileError::NotFound);
        };
        let previous = profile.last_launched_at_unix;
        profile.last_launched_at_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        if let Err(error) = self.persist() {
            if let Some(profile) = self.document.profiles.get_mut(&id) {
                profile.last_launched_at_unix = previous;
            }
            return Err(error);
        }
        Ok(())
    }

    pub fn add_profile(&mut self, name: &str, place_id: u64) -> Result<Uuid, LaunchProfileError> {
        let name = name.trim();
        if !(2..=40).contains(&name.chars().count())
            || name.chars().any(char::is_control)
            || place_id == 0
        {
            return Err(LaunchProfileError::InvalidProfile);
        }
        if self
            .document
            .profiles
            .values()
            .any(|profile| profile.name.eq_ignore_ascii_case(name))
        {
            return Err(LaunchProfileError::Duplicate);
        }
        let created_at_unix = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs() as i64;
        let profile = LaunchProfile {
            id: Uuid::now_v7(),
            name: name.to_owned(),
            place_id,
            created_at_unix,
            last_launched_at_unix: 0,
        };
        let id = profile.id;
        self.document.profiles.insert(id, profile);
        if self.document.active_profile_id.is_none() {
            self.document.active_profile_id = Some(id);
        }
        self.persist()?;
        Ok(id)
    }

    pub fn set_active(&mut self, id: Uuid) -> Result<(), LaunchProfileError> {
        if !self.document.profiles.contains_key(&id) {
            return Err(LaunchProfileError::NotFound);
        }
        self.document.active_profile_id = Some(id);
        self.persist()
    }

    pub fn remove(&mut self, id: Uuid) -> Result<LaunchProfile, LaunchProfileError> {
        let removed = self
            .document
            .profiles
            .remove(&id)
            .ok_or(LaunchProfileError::NotFound)?;
        if self.document.active_profile_id == Some(id) {
            self.document.active_profile_id = self.document.profiles.keys().next().copied();
        }
        self.persist()?;
        Ok(removed)
    }

    fn persist(&mut self) -> Result<(), LaunchProfileError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(&self.document)?;
        let temporary = self.path.with_extension(format!("{}.tmp", Uuid::now_v7()));
        let backup = backup_path(&self.path);
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&temporary);
            return Err(LaunchProfileError::Io(error));
        }
        drop(file);

        let had_previous = self.path.exists();
        if had_previous {
            let _ = fs::remove_file(&backup);
            fs::rename(&self.path, &backup)?;
        }
        if let Err(error) = fs::rename(&temporary, &self.path) {
            if had_previous {
                let _ = fs::rename(&backup, &self.path);
            }
            let _ = fs::remove_file(&temporary);
            return Err(LaunchProfileError::Io(error));
        }
        if had_previous {
            let _ = fs::remove_file(backup);
        }
        Ok(())
    }

    fn reconcile_active(&mut self) {
        let active_exists = self
            .document
            .active_profile_id
            .is_some_and(|id| self.document.profiles.contains_key(&id));
        if !active_exists {
            self.document.active_profile_id = self.document.profiles.keys().next().copied();
        }
    }
}

/// A locally saved public Discord, Yapin or Roblox Communities destination.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommunityBookmark {
    pub id: Uuid,
    pub name: String,
    pub url: String,
    pub created_at_unix: i64,
}
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct CommunityBookmarkDocument {
    version: u32,
    bookmarks: BTreeMap<Uuid, CommunityBookmark>,
}
impl Default for CommunityBookmarkDocument {
    fn default() -> Self {
        Self {
            version: DOCUMENT_VERSION,
            bookmarks: BTreeMap::new(),
        }
    }
}
#[derive(Debug, Error)]
pub enum CommunityBookmarkError {
    #[error("community bookmark already exists")]
    Duplicate,
    #[error("community bookmark was not found")]
    NotFound,
    #[error("name or supported HTTPS community URL is invalid")]
    InvalidBookmark,
    #[error("community bookmark document version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("community bookmark data could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("community bookmark data is malformed")]
    Json(#[from] serde_json::Error),
}
/// Persistent public-community shortcuts; arbitrary sites and private-server URLs are rejected.
pub struct CommunityBookmarkStore {
    path: PathBuf,
    document: CommunityBookmarkDocument,
}
impl CommunityBookmarkStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, CommunityBookmarkError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let backup = path.with_extension("json.bak");
        if !path.exists() && backup.exists() {
            fs::rename(&backup, &path)?;
        }
        let document = if path.exists() {
            let bytes = fs::read(&path)?;
            let document: CommunityBookmarkDocument = serde_json::from_slice(&bytes)?;
            if document.version != DOCUMENT_VERSION {
                return Err(CommunityBookmarkError::UnsupportedVersion(document.version));
            }
            document
        } else {
            CommunityBookmarkDocument::default()
        };
        Ok(Self { path, document })
    }
    pub fn list(&self) -> Vec<CommunityBookmark> {
        let mut values = self
            .document
            .bookmarks
            .values()
            .cloned()
            .collect::<Vec<_>>();
        values.sort_by_key(|item| std::cmp::Reverse(item.created_at_unix));
        values
    }
    pub fn add(&mut self, name: &str, raw_url: &str) -> Result<Uuid, CommunityBookmarkError> {
        let name = name.trim();
        if !(2..=40).contains(&name.chars().count()) || name.chars().any(char::is_control) {
            return Err(CommunityBookmarkError::InvalidBookmark);
        }
        let url = validate_community_bookmark_url(raw_url)?;
        if self.document.bookmarks.values().any(|item| item.url == url) {
            return Err(CommunityBookmarkError::Duplicate);
        }
        let item = CommunityBookmark {
            id: Uuid::now_v7(),
            name: name.to_owned(),
            url,
            created_at_unix: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs() as i64,
        };
        let id = item.id;
        self.document.bookmarks.insert(id, item);
        if let Err(error) = self.persist() {
            self.document.bookmarks.remove(&id);
            return Err(error);
        }
        Ok(id)
    }
    pub fn remove(&mut self, id: Uuid) -> Result<CommunityBookmark, CommunityBookmarkError> {
        let item = self
            .document
            .bookmarks
            .remove(&id)
            .ok_or(CommunityBookmarkError::NotFound)?;
        if let Err(error) = self.persist() {
            self.document.bookmarks.insert(id, item.clone());
            return Err(error);
        }
        Ok(item)
    }
    fn persist(&mut self) -> Result<(), CommunityBookmarkError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(&self.document)?;
        let temporary = self.path.with_extension(format!("{}.tmp", Uuid::now_v7()));
        let backup = self.path.with_extension("json.bak");
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&temporary);
            return Err(CommunityBookmarkError::Io(error));
        }
        drop(file);
        let had_previous = self.path.exists();
        if had_previous {
            let _ = fs::remove_file(&backup);
            fs::rename(&self.path, &backup)?;
        }
        if let Err(error) = fs::rename(&temporary, &self.path) {
            if had_previous {
                let _ = fs::rename(&backup, &self.path);
            }
            let _ = fs::remove_file(&temporary);
            return Err(CommunityBookmarkError::Io(error));
        }
        if had_previous {
            let _ = fs::remove_file(backup);
        }
        Ok(())
    }
}
fn validate_community_bookmark_url(raw_url: &str) -> Result<String, CommunityBookmarkError> {
    let raw_url = raw_url.trim();
    if raw_url.is_empty()
        || raw_url.len() > 2048
        || raw_url.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(CommunityBookmarkError::InvalidBookmark);
    }
    let parsed = Url::parse(raw_url).map_err(|_| CommunityBookmarkError::InvalidBookmark)?;
    if parsed.scheme() != "https"
        || !parsed.username().is_empty()
        || parsed.password().is_some()
        || parsed.port().is_some()
        || parsed.query().is_some()
        || parsed.fragment().is_some()
    {
        return Err(CommunityBookmarkError::InvalidBookmark);
    }
    let host = parsed.host_str().unwrap_or_default().to_ascii_lowercase();
    let segments = parsed
        .path_segments()
        .map(|parts| parts.collect::<Vec<_>>())
        .unwrap_or_default();
    let valid = match host.as_str() {
        "discord.gg" => segments.len() == 1 && !segments[0].is_empty(),
        "discord.com" | "www.discord.com" => {
            (segments.len() == 2 && segments[0] == "invite" && !segments[1].is_empty())
                || (segments.len() == 2 && segments[0] == "servers" && !segments[1].is_empty())
        }
        "yapin.gg" | "www.yapin.gg" => {
            segments.len() == 2 && segments[0] == "invite" && !segments[1].is_empty()
        }
        "roblox.com" | "www.roblox.com" => {
            segments.first() == Some(&"communities")
                && (segments.len() == 1 || (segments.len() == 2 && !segments[1].is_empty()))
        }
        _ => false,
    };
    if !valid {
        return Err(CommunityBookmarkError::InvalidBookmark);
    }
    Ok(parsed.to_string())
}
/// Configuration scope for a Phenoix feature profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConfigScope {
    Base,
    Account,
    Game,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfigDocument {
    version: u32,
    base: BTreeMap<String, serde_json::Value>,
    accounts: BTreeMap<Uuid, BTreeMap<String, serde_json::Value>>,
    games: BTreeMap<String, BTreeMap<String, serde_json::Value>>,
}

impl Default for ConfigDocument {
    fn default() -> Self {
        Self {
            version: DOCUMENT_VERSION,
            base: BTreeMap::new(),
            accounts: BTreeMap::new(),
            games: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Error)]
pub enum ConfigProfileError {
    #[error("feature ID must be a lowercase identifier")]
    InvalidFeatureId,
    #[error("feature configuration must be a JSON object")]
    InvalidConfig,
    #[error("feature configuration exceeds the 64 KiB limit")]
    ConfigTooLarge,
    #[error("account scope requires an account profile")]
    MissingAccount,
    #[error("game scope requires a public place ID")]
    MissingGame,
    #[error("configuration document version {0} is not supported")]
    UnsupportedVersion(u32),
    #[error("configuration data could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("configuration data is malformed")]
    Json(#[from] serde_json::Error),
}

/// Versioned Base → Account → Game configuration with recursive object merging.
/// Unknown JSON fields are retained as data, but no imported value is ever executed.
pub struct ConfigProfileStore {
    path: PathBuf,
    document: ConfigDocument,
}

impl ConfigProfileStore {
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, ConfigProfileError> {
        let path = path.into();
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let backup = path.with_extension("json.bak");
        if !path.exists() && backup.exists() {
            fs::rename(&backup, &path)?;
        }
        let document = if path.exists() {
            let bytes = fs::read(&path)?;
            let document: ConfigDocument = serde_json::from_slice(&bytes)?;
            if document.version != DOCUMENT_VERSION {
                return Err(ConfigProfileError::UnsupportedVersion(document.version));
            }
            document
        } else {
            ConfigDocument::default()
        };
        Ok(Self { path, document })
    }

    pub fn save(
        &mut self,
        scope: ConfigScope,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
        feature_id: &str,
        config: serde_json::Value,
    ) -> Result<(), ConfigProfileError> {
        validate_feature_id(feature_id)?;
        if !config.is_object() {
            return Err(ConfigProfileError::InvalidConfig);
        }
        if serde_json::to_vec(&config)?.len() > 64 * 1024 {
            return Err(ConfigProfileError::ConfigTooLarge);
        }

        match scope {
            ConfigScope::Base => {
                self.document.base.insert(feature_id.to_owned(), config);
            }
            ConfigScope::Account => {
                let id = account_id.ok_or(ConfigProfileError::MissingAccount)?;
                self.document
                    .accounts
                    .entry(id)
                    .or_default()
                    .insert(feature_id.to_owned(), config);
            }
            ConfigScope::Game => {
                let id = place_id
                    .filter(|id| *id > 0)
                    .ok_or(ConfigProfileError::MissingGame)?;
                self.document
                    .games
                    .entry(id.to_string())
                    .or_default()
                    .insert(feature_id.to_owned(), config);
            }
        }
        self.persist()
    }

    /// Returns the stored object for one scope without applying inheritance.
    /// Missing layers resolve to an empty JSON object.
    pub fn get_layer(
        &self,
        scope: ConfigScope,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
        feature_id: &str,
    ) -> Result<serde_json::Value, ConfigProfileError> {
        validate_feature_id(feature_id)?;
        let value = match scope {
            ConfigScope::Base => self.document.base.get(feature_id),
            ConfigScope::Account => {
                let id = account_id.ok_or(ConfigProfileError::MissingAccount)?;
                self.document
                    .accounts
                    .get(&id)
                    .and_then(|items| items.get(feature_id))
            }
            ConfigScope::Game => {
                let id = place_id
                    .filter(|id| *id > 0)
                    .ok_or(ConfigProfileError::MissingGame)?;
                self.document
                    .games
                    .get(&id.to_string())
                    .and_then(|items| items.get(feature_id))
            }
        };
        Ok(value
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new())))
    }

    /// Resolves the full Base → Account → Game object with one proposed layer applied.
    /// The caller can validate this result before persisting the proposed override.
    pub fn resolve_with_override(
        &self,
        scope: ConfigScope,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
        feature_id: &str,
        override_config: serde_json::Value,
    ) -> Result<serde_json::Value, ConfigProfileError> {
        validate_feature_id(feature_id)?;
        if !override_config.is_object() {
            return Err(ConfigProfileError::InvalidConfig);
        }
        if serde_json::to_vec(&override_config)?.len() > 64 * 1024 {
            return Err(ConfigProfileError::ConfigTooLarge);
        }

        let mut resolved = if scope == ConfigScope::Base {
            override_config.clone()
        } else {
            self.document
                .base
                .get(feature_id)
                .cloned()
                .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()))
        };

        let account_layer = if scope == ConfigScope::Account {
            Some(&override_config)
        } else {
            account_id.and_then(|id| {
                self.document
                    .accounts
                    .get(&id)
                    .and_then(|items| items.get(feature_id))
            })
        };
        if scope == ConfigScope::Account && account_id.is_none() {
            return Err(ConfigProfileError::MissingAccount);
        }
        if let Some(config) = account_layer {
            merge_json(&mut resolved, config.clone());
        }

        let game_layer = if scope == ConfigScope::Game {
            let id = place_id
                .filter(|id| *id > 0)
                .ok_or(ConfigProfileError::MissingGame)?;
            let _ = id;
            Some(&override_config)
        } else {
            place_id.filter(|id| *id > 0).and_then(|id| {
                self.document
                    .games
                    .get(&id.to_string())
                    .and_then(|items| items.get(feature_id))
            })
        };
        if let Some(config) = game_layer {
            merge_json(&mut resolved, config.clone());
        }
        Ok(resolved)
    }

    /// Resolves the full Base → Account → Game configuration with schema defaults
    /// as the starting point. This method is read-only and safe for preview rendering.
    pub fn resolve_with_defaults(
        &self,
        feature_id: &str,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
        base_defaults: serde_json::Value,
    ) -> Result<serde_json::Value, ConfigProfileError> {
        validate_feature_id(feature_id)?;
        if !base_defaults.is_object() {
            return Err(ConfigProfileError::InvalidConfig);
        }
        if serde_json::to_vec(&base_defaults)?.len() > 64 * 1024 {
            return Err(ConfigProfileError::ConfigTooLarge);
        }

        let mut resolved = base_defaults;
        if let Some(config) = self.document.base.get(feature_id) {
            merge_json(&mut resolved, config.clone());
        }
        if let Some(id) = account_id {
            if let Some(config) = self
                .document
                .accounts
                .get(&id)
                .and_then(|items| items.get(feature_id))
            {
                merge_json(&mut resolved, config.clone());
            }
        }
        if let Some(id) = place_id.filter(|id| *id > 0) {
            if let Some(config) = self
                .document
                .games
                .get(&id.to_string())
                .and_then(|items| items.get(feature_id))
            {
                merge_json(&mut resolved, config.clone());
            }
        }
        Ok(resolved)
    }

    /// Resolves the full Base → Account → Game object with a proposed layer applied,
    /// using the supplied schema defaults when no Base layer has been saved yet.
    /// This method never writes to disk.
    pub fn resolve_with_defaults_override(
        &self,
        scope: ConfigScope,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
        feature_id: &str,
        base_defaults: serde_json::Value,
        override_config: serde_json::Value,
    ) -> Result<serde_json::Value, ConfigProfileError> {
        validate_feature_id(feature_id)?;
        if !base_defaults.is_object() || !override_config.is_object() {
            return Err(ConfigProfileError::InvalidConfig);
        }
        if serde_json::to_vec(&base_defaults)?.len() > 64 * 1024
            || serde_json::to_vec(&override_config)?.len() > 64 * 1024
        {
            return Err(ConfigProfileError::ConfigTooLarge);
        }

        let mut resolved = base_defaults;
        if let Some(stored_base) = self.document.base.get(feature_id) {
            merge_json(&mut resolved, stored_base.clone());
        }
        if scope == ConfigScope::Base {
            merge_json(&mut resolved, override_config.clone());
        }

        if scope == ConfigScope::Account && account_id.is_none() {
            return Err(ConfigProfileError::MissingAccount);
        }
        let account_config = if scope == ConfigScope::Account {
            Some(&override_config)
        } else {
            account_id.and_then(|id| {
                self.document
                    .accounts
                    .get(&id)
                    .and_then(|items| items.get(feature_id))
            })
        };
        if let Some(config) = account_config {
            merge_json(&mut resolved, config.clone());
        }

        if scope == ConfigScope::Game && place_id.is_none_or(|id| id == 0) {
            return Err(ConfigProfileError::MissingGame);
        }
        let game_config = if scope == ConfigScope::Game {
            Some(&override_config)
        } else {
            place_id.filter(|id| *id > 0).and_then(|id| {
                self.document
                    .games
                    .get(&id.to_string())
                    .and_then(|items| items.get(feature_id))
            })
        };
        if let Some(config) = game_config {
            merge_json(&mut resolved, config.clone());
        }
        Ok(resolved)
    }

    /// Saves schema defaults and the selected partial layer in one document transaction.
    /// A failed persistence operation restores the in-memory document as well.
    pub fn save_layer_with_defaults(
        &mut self,
        scope: ConfigScope,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
        feature_id: &str,
        base_defaults: serde_json::Value,
        config: serde_json::Value,
    ) -> Result<(), ConfigProfileError> {
        validate_feature_id(feature_id)?;
        if !base_defaults.is_object() || !config.is_object() {
            return Err(ConfigProfileError::InvalidConfig);
        }
        if serde_json::to_vec(&base_defaults)?.len() > 64 * 1024
            || serde_json::to_vec(&config)?.len() > 64 * 1024
        {
            return Err(ConfigProfileError::ConfigTooLarge);
        }
        if scope == ConfigScope::Account && account_id.is_none() {
            return Err(ConfigProfileError::MissingAccount);
        }
        if scope == ConfigScope::Game && place_id.is_none_or(|id| id == 0) {
            return Err(ConfigProfileError::MissingGame);
        }

        let previous = self.document.clone();
        let mut complete_base = base_defaults;
        if let Some(stored_base) = self.document.base.get(feature_id) {
            merge_json(&mut complete_base, stored_base.clone());
        }

        if scope == ConfigScope::Base {
            merge_json(&mut complete_base, config);
            self.document
                .base
                .insert(feature_id.to_owned(), complete_base);
        } else {
            self.document
                .base
                .insert(feature_id.to_owned(), complete_base);
            match scope {
                ConfigScope::Account => {
                    self.document
                        .accounts
                        .entry(account_id.expect("validated above"))
                        .or_default()
                        .insert(feature_id.to_owned(), config);
                }
                ConfigScope::Game => {
                    self.document
                        .games
                        .entry(place_id.expect("validated above").to_string())
                        .or_default()
                        .insert(feature_id.to_owned(), config);
                }
                ConfigScope::Base => unreachable!("handled above"),
            }
        }

        if let Err(error) = self.persist() {
            self.document = previous;
            return Err(error);
        }
        Ok(())
    }

    pub fn resolve(
        &self,
        feature_id: &str,
        account_id: Option<Uuid>,
        place_id: Option<u64>,
    ) -> serde_json::Value {
        let mut resolved = self
            .document
            .base
            .get(feature_id)
            .cloned()
            .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()));

        if let Some(id) = account_id {
            if let Some(config) = self
                .document
                .accounts
                .get(&id)
                .and_then(|profiles| profiles.get(feature_id))
            {
                merge_json(&mut resolved, config.clone());
            }
        }

        if let Some(id) = place_id.filter(|id| *id > 0) {
            if let Some(config) = self
                .document
                .games
                .get(&id.to_string())
                .and_then(|profiles| profiles.get(feature_id))
            {
                merge_json(&mut resolved, config.clone());
            }
        }
        resolved
    }

    fn persist(&mut self) -> Result<(), ConfigProfileError> {
        if let Some(parent) = self.path.parent() {
            fs::create_dir_all(parent)?;
        }
        let bytes = serde_json::to_vec_pretty(&self.document)?;
        let temporary = self.path.with_extension(format!("{}.tmp", Uuid::now_v7()));
        let backup = self.path.with_extension("json.bak");

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)?;
        if let Err(error) = file.write_all(&bytes).and_then(|()| file.sync_all()) {
            let _ = fs::remove_file(&temporary);
            return Err(ConfigProfileError::Io(error));
        }
        drop(file);

        let had_previous = self.path.exists();
        if had_previous {
            let _ = fs::remove_file(&backup);
            fs::rename(&self.path, &backup)?;
        }
        if let Err(error) = fs::rename(&temporary, &self.path) {
            if had_previous {
                let _ = fs::rename(&backup, &self.path);
            }
            let _ = fs::remove_file(&temporary);
            return Err(ConfigProfileError::Io(error));
        }
        if had_previous {
            let _ = fs::remove_file(backup);
        }
        Ok(())
    }
}

fn validate_feature_id(feature_id: &str) -> Result<(), ConfigProfileError> {
    if !(2..=64).contains(&feature_id.len())
        || !feature_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
    {
        return Err(ConfigProfileError::InvalidFeatureId);
    }
    Ok(())
}

fn merge_json(target: &mut serde_json::Value, overlay: serde_json::Value) {
    match (target, overlay) {
        (serde_json::Value::Object(target), serde_json::Value::Object(overlay)) => {
            for (key, value) in overlay {
                match target.get_mut(&key) {
                    Some(existing) => merge_json(existing, value),
                    None => {
                        target.insert(key, value);
                    }
                }
            }
        }
        (target, overlay) => *target = overlay,
    }
}

fn backup_path(path: &Path) -> PathBuf {
    path.with_extension("json.bak")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file() -> PathBuf {
        std::env::temp_dir().join(format!("phenoix-accounts-{}.json", Uuid::now_v7()))
    }

    #[test]
    fn configuration_layers_merge_base_account_then_game() {
        let path = temp_file();
        let mut store = ConfigProfileStore::open(&path).expect("open");
        let account = Uuid::now_v7();

        store
            .save(
                ConfigScope::Base,
                None,
                None,
                "frame_pacer",
                serde_json::json!({"target":60,"telemetry":{"enabled":true,"window":120}}),
            )
            .expect("save base");
        store
            .save(
                ConfigScope::Account,
                Some(account),
                None,
                "frame_pacer",
                serde_json::json!({"telemetry":{"window":240}}),
            )
            .expect("save account");
        store
            .save(
                ConfigScope::Game,
                None,
                Some(1818),
                "frame_pacer",
                serde_json::json!({"target":144}),
            )
            .expect("save game");

        assert_eq!(
            store.resolve("frame_pacer", Some(account), Some(1818)),
            serde_json::json!({"target":144,"telemetry":{"enabled":true,"window":240}})
        );
        drop(store);

        let reopened = ConfigProfileStore::open(&path).expect("reopen");
        assert_eq!(
            reopened.resolve("frame_pacer", Some(account), Some(1818)),
            serde_json::json!({"target":144,"telemetry":{"enabled":true,"window":240}})
        );
        assert_eq!(
            reopened
                .get_layer(ConfigScope::Account, Some(account), None, "frame_pacer")
                .expect("get account layer"),
            serde_json::json!({"telemetry":{"window":240}})
        );
        assert_eq!(
            reopened
                .get_layer(ConfigScope::Base, None, None, "missing_feature")
                .expect("empty layer"),
            serde_json::json!({})
        );
        assert_eq!(
            reopened
                .resolve_with_override(
                    ConfigScope::Account,
                    Some(account),
                    Some(1818),
                    "frame_pacer",
                    serde_json::json!({"telemetry":{"window":360}}),
                )
                .expect("candidate resolution"),
            serde_json::json!({"target":144,"telemetry":{"enabled":true,"window":360}})
        );
        assert!(matches!(
            reopened.resolve_with_override(
                ConfigScope::Game,
                Some(account),
                Some(1818),
                "frame_pacer",
                serde_json::json!(["not an object"]),
            ),
            Err(ConfigProfileError::InvalidConfig)
        ));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn candidate_account_override_uses_defaults_without_mutating_store() {
        let path = temp_file();
        let store = ConfigProfileStore::open(&path).expect("open");
        let account = Uuid::now_v7();
        let defaults = serde_json::json!({"enabled":false,"target":120});
        let candidate = store
            .resolve_with_defaults_override(
                ConfigScope::Account,
                Some(account),
                None,
                "frame_pacer",
                defaults,
                serde_json::json!({"target":144}),
            )
            .expect("candidate");
        assert_eq!(candidate, serde_json::json!({"enabled":false,"target":144}));
        assert_eq!(
            store
                .get_layer(ConfigScope::Base, None, None, "frame_pacer")
                .expect("base"),
            serde_json::json!({})
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn preview_resolution_uses_defaults_then_base_account_and_game() {
        let path = temp_file();
        let mut store = ConfigProfileStore::open(&path).expect("open");
        let account = Uuid::now_v7();
        store
            .save(
                ConfigScope::Base,
                None,
                None,
                "frame_pacer",
                serde_json::json!({"target":90}),
            )
            .expect("base");
        store
            .save(
                ConfigScope::Account,
                Some(account),
                None,
                "frame_pacer",
                serde_json::json!({"telemetry":{"window":240}}),
            )
            .expect("account");
        store
            .save(
                ConfigScope::Game,
                None,
                Some(1818),
                "frame_pacer",
                serde_json::json!({"target":165}),
            )
            .expect("game");
        let resolved = store.resolve_with_defaults(
            "frame_pacer",
            Some(account),
            Some(1818),
            serde_json::json!({"enabled":false,"target":60,"telemetry":{"enabled":true,"window":120}}),
        ).expect("resolved config");
        assert_eq!(
            resolved,
            serde_json::json!({"enabled":false,"target":165,"telemetry":{"enabled":true,"window":240}})
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn candidate_resolution_fills_missing_base_defaults_before_overlays() {
        let path = temp_file();
        let mut store = ConfigProfileStore::open(&path).expect("open");
        store
            .save(
                ConfigScope::Base,
                None,
                None,
                "frame_pacer",
                serde_json::json!({"target":120}),
            )
            .expect("legacy partial base");
        let account = Uuid::now_v7();
        let candidate = store
            .resolve_with_defaults_override(
                ConfigScope::Account,
                Some(account),
                None,
                "frame_pacer",
                serde_json::json!({"enabled":false,"target":60}),
                serde_json::json!({"target":144}),
            )
            .expect("candidate");
        assert_eq!(candidate, serde_json::json!({"enabled":false,"target":144}));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn base_save_merges_schema_defaults_with_user_values() {
        let path = temp_file();
        let mut store = ConfigProfileStore::open(&path).expect("open");
        store
            .save_layer_with_defaults(
                ConfigScope::Base,
                None,
                None,
                "frame_pacer",
                serde_json::json!({"enabled":false,"target":60}),
                serde_json::json!({"target":144}),
            )
            .expect("base save");
        assert_eq!(
            store
                .get_layer(ConfigScope::Base, None, None, "frame_pacer")
                .expect("base"),
            serde_json::json!({"enabled":false,"target":144})
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn save_layer_with_defaults_writes_both_layers_and_reopens() {
        let path = temp_file();
        let mut store = ConfigProfileStore::open(&path).expect("open");
        let account = Uuid::now_v7();
        store
            .save_layer_with_defaults(
                ConfigScope::Account,
                Some(account),
                None,
                "frame_pacer",
                serde_json::json!({"enabled":false,"target":120}),
                serde_json::json!({"target":144}),
            )
            .expect("atomic save");
        assert_eq!(
            store.resolve("frame_pacer", Some(account), None),
            serde_json::json!({"enabled":false,"target":144})
        );
        drop(store);
        let reopened = ConfigProfileStore::open(&path).expect("reopen");
        assert_eq!(
            reopened.resolve("frame_pacer", Some(account), None),
            serde_json::json!({"enabled":false,"target":144})
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn configuration_store_rejects_invalid_feature_ids_and_non_objects() {
        let path = temp_file();
        let mut store = ConfigProfileStore::open(&path).expect("open");
        assert!(matches!(
            store.save(
                ConfigScope::Base,
                None,
                None,
                "../bad",
                serde_json::json!({})
            ),
            Err(ConfigProfileError::InvalidFeatureId)
        ));
        assert!(matches!(
            store.save(
                ConfigScope::Base,
                None,
                None,
                "frame_pacer",
                serde_json::json!([])
            ),
            Err(ConfigProfileError::InvalidConfig)
        ));
        assert!(matches!(
            store.save(
                ConfigScope::Account,
                None,
                None,
                "frame_pacer",
                serde_json::json!({})
            ),
            Err(ConfigProfileError::MissingAccount)
        ));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn saved_experience_profiles_survive_reopen() {
        let path = temp_file();
        let mut store = LaunchProfileStore::open(&path).expect("open");
        let id = store.add_profile("My favourite game", 1818).expect("add");
        assert_eq!(store.active_profile_id(), Some(id));
        drop(store);

        let reopened = LaunchProfileStore::open(&path).expect("reopen");
        let active = reopened.active_profile().expect("active preset");
        assert_eq!(active.name, "My favourite game");
        assert_eq!(active.place_id, 1818);
        let _ = fs::remove_file(path);
    }

    #[test]
    fn saved_experience_profiles_reject_invalid_ids_and_duplicate_names() {
        let path = temp_file();
        let mut store = LaunchProfileStore::open(&path).expect("open");
        assert!(matches!(
            store.add_profile("bad", 0),
            Err(LaunchProfileError::InvalidProfile)
        ));
        store.add_profile("Crossroads", 1818).expect("first");
        assert!(matches!(
            store.add_profile("crossroads", 1818),
            Err(LaunchProfileError::Duplicate)
        ));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn profile_survives_reopen_and_active_selection() {
        let path = temp_file();
        let mut store = AccountStore::open(&path).expect("open");
        let id = store
            .add_profile("Example_User", "Example", 123456)
            .expect("add");
        assert_eq!(store.active_profile_id(), Some(id));
        store.set_active(id).expect("activate");
        drop(store);

        let reopened = AccountStore::open(&path).expect("reopen");
        let profile = reopened.active_profile().expect("active profile");
        assert_eq!(profile.username, "Example_User");
        assert_eq!(profile.user_id, 123456);
        assert_eq!(
            profile.auth_state,
            phenoix_core::AuthState::ManualVerificationRequired
        );
        let _ = fs::remove_file(path);
    }

    #[test]
    fn invalid_metadata_and_duplicate_user_ids_are_rejected() {
        let path = temp_file();
        let mut store = AccountStore::open(&path).expect("open");
        assert!(matches!(
            store.add_profile("x", "Name", 1),
            Err(AccountStoreError::InvalidProfile)
        ));
        store.add_profile("Example", "Example", 7).expect("first");
        assert!(matches!(
            store.add_profile("Second", "Second", 7),
            Err(AccountStoreError::Duplicate)
        ));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn removing_active_profile_selects_next_available_profile() {
        let path = temp_file();
        let mut store = AccountStore::open(&path).expect("open");
        let first = store.add_profile("First_User", "First", 10).expect("first");
        let second = store
            .add_profile("Second_User", "Second", 11)
            .expect("second");
        store.set_active(first).expect("activate first");
        store.remove(first).expect("remove first");
        assert_eq!(store.active_profile_id(), Some(second));
        let _ = fs::remove_file(path);
    }
}

#[cfg(test)]
mod recent_launch_and_community_bookmark_tests {
    use super::*;
    fn temp(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("phenoix-{label}-{}.json", Uuid::now_v7()))
    }
    #[test]
    fn legacy_launch_profiles_load_without_timestamp() {
        let path = temp("legacy");
        let id = Uuid::now_v7();
        let mut profiles = serde_json::Map::new();
        profiles.insert(
            id.to_string(),
            serde_json::json!({"id":id,"name":"Legacy","place_id":3,"created_at_unix":10}),
        );
        let doc = serde_json::json!({"version":DOCUMENT_VERSION,"profiles":profiles,"active_profile_id":id});
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        let store = LaunchProfileStore::open(&path).unwrap();
        assert_eq!(store.list()[0].last_launched_at_unix, 0);
        let _ = fs::remove_file(path);
    }
    #[test]
    fn recent_launches_sort_before_unplayed() {
        let path = temp("recent");
        let mut store = LaunchProfileStore::open(&path).unwrap();
        let unplayed = store.add_profile("Unplayed", 3).unwrap();
        let old = store.add_profile("Old played", 4).unwrap();
        let recent = store.add_profile("Recent", 5).unwrap();
        store
            .document
            .profiles
            .get_mut(&old)
            .unwrap()
            .last_launched_at_unix = 100;
        store
            .document
            .profiles
            .get_mut(&recent)
            .unwrap()
            .last_launched_at_unix = 200;
        let list = store.list();
        assert_eq!(list[0].id, recent);
        assert_eq!(list[1].id, old);
        assert_eq!(list[2].id, unplayed);
        let _ = fs::remove_file(path);
    }
    #[test]
    fn community_bookmarks_persist_remove_and_block_private_server_urls() {
        let path = temp("community");
        let mut store = CommunityBookmarkStore::open(&path).unwrap();
        let id = store
            .add("My Discord", "https://discord.gg/example")
            .unwrap();
        assert!(
            store
                .add(
                    "Private server",
                    "https://www.roblox.com/games/123?privateServerLinkCode=secret"
                )
                .is_err()
        );
        assert!(
            store
                .add("Not secure", "http://discord.gg/example")
                .is_err()
        );
        drop(store);
        let mut reopened = CommunityBookmarkStore::open(&path).unwrap();
        assert_eq!(reopened.list().len(), 1);
        reopened.remove(id).unwrap();
        assert!(reopened.list().is_empty());
        let _ = fs::remove_file(path);
    }
    #[test]
    fn only_supported_public_community_urls_are_accepted() {
        assert!(validate_community_bookmark_url("https://yapin.gg/invite/SNZR").is_ok());
        assert!(validate_community_bookmark_url("https://www.roblox.com/communities").is_ok());
        assert!(validate_community_bookmark_url("https://discord.com/invite/example").is_ok());
        assert!(validate_community_bookmark_url("https://example.com/community").is_err());
        assert!(validate_community_bookmark_url("https://user:pass@discord.gg/example").is_err());
        assert!(validate_community_bookmark_url("https://discord.gg/example?track=1").is_err());
    }
}


#[cfg(test)]
mod account_link_tests {
    use super::*;

    fn temp_path() -> PathBuf {
        std::env::temp_dir().join(format!("phenoix-oauth-account-{}.json", Uuid::now_v7()))
    }

    #[test]
    fn verified_roblox_identity_is_saved_and_restored() {
        let path = temp_path();
        let mut store = AccountStore::open(&path).expect("open account store");
        let id = store
            .link_verified_profile("Truwty", "Truwty", 123_456_789)
            .expect("link verified profile");

        let profile = store.get(id).expect("linked profile");
        assert_eq!(profile.username, "Truwty");
        assert_eq!(profile.display_name, "Truwty");
        assert_eq!(profile.user_id, 123_456_789);
        assert!(matches!(&profile.auth_state, AuthState::Linked { .. }));
        assert_eq!(store.active_profile_id(), Some(id));

        drop(store);
        let reopened = AccountStore::open(&path).expect("reopen account store");
        let restored = reopened.get(id).expect("restored profile");
        assert_eq!(restored.user_id, 123_456_789);
        assert!(matches!(&restored.auth_state, AuthState::Linked { .. }));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn linking_the_same_roblox_user_updates_the_existing_profile() {
        let path = temp_path();
        let mut store = AccountStore::open(&path).expect("open account store");
        let first = store
            .link_verified_profile("OldName", "Old Display", 987_654_321)
            .expect("initial link");
        let second = store
            .link_verified_profile("NewName", "New Display", 987_654_321)
            .expect("refresh identity");

        assert_eq!(first, second);
        assert_eq!(store.list().len(), 1);
        let profile = store.get(first).expect("updated profile");
        assert_eq!(profile.username, "NewName");
        assert_eq!(profile.display_name, "New Display");
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn verified_identity_rejects_invalid_claims() {
        let path = temp_path();
        let mut store = AccountStore::open(&path).expect("open account store");
        assert!(matches!(
            store.link_verified_profile("a", "Display", 123),
            Err(AccountStoreError::InvalidProfile)
        ));
        assert!(matches!(
            store.link_verified_profile("ValidName", "Bad\nDisplay", 123),
            Err(AccountStoreError::InvalidProfile)
        ));
        assert!(matches!(
            store.link_verified_profile("ValidName", "Display", 0),
            Err(AccountStoreError::InvalidProfile)
        ));
        assert!(store.list().is_empty());
        let _ = fs::remove_file(&path);
    }
}
