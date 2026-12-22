#![forbid(unsafe_code)]

//! Local account labels and preferences. Roblox session credentials are never read or stored.

use std::collections::BTreeMap;
use phenoix_core::{AccountProfile};
use thiserror::Error;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum AccountStoreError {
    #[error("account profile already exists")]
    Duplicate,
    #[error("account profile was not found")]
    NotFound,
}

#[derive(Default)]
pub struct AccountRegistry {
    profiles: BTreeMap<Uuid, AccountProfile>,
}

impl AccountRegistry {
    pub fn insert(&mut self, profile: AccountProfile) -> Result<(), AccountStoreError> {
        if self.profiles.contains_key(&profile.id) {
            return Err(AccountStoreError::Duplicate);
        }
        self.profiles.insert(profile.id, profile);
        Ok(())
    }

    pub fn get(&self, id: &Uuid) -> Option<&AccountProfile> {
        self.profiles.get(id)
    }

    pub fn remove(&mut self, id: &Uuid) -> Result<AccountProfile, AccountStoreError> {
        self.profiles.remove(id).ok_or(AccountStoreError::NotFound)
    }

    pub fn iter(&self) -> impl Iterator<Item = &AccountProfile> {
        self.profiles.values()
    }
}
