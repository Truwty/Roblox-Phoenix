#![forbid(unsafe_code)]

//! Persistent, metadata-only Roblox account profiles.
//! Roblox passwords, cookies, access tokens and session state are never read or stored.

use phenoix_core::AccountProfile;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use thiserror::Error;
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

    pub fn list(&self) -> Vec<LaunchProfile> {
        self.document.profiles.values().cloned().collect()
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
