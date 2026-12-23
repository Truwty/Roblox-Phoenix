use serde::{Deserialize, Serialize};
use smallvec::SmallVec;
use uuid::Uuid;

/// Stable local identity for an account profile.
pub type AccountId = Uuid;

/// Stable identity for a Phenoix mod profile.
pub type ProfileId = Uuid;

/// A Roblox region label selected by the user; it is not a server locator.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RegionCode(pub String);

/// User-defined account tags.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountTag {
    Main,
    Alt,
    Trading,
    Development,
    Testing,
}

/// Authentication is deliberately not inferred from or backed by local Roblox cookies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum AuthState {
    NotLinked,
    ManualVerificationRequired,
    Linked { linked_at_unix: i64 },
    Unknown,
}

/// Local metadata for a Roblox identity. No password, cookie, session token, or HWID is stored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AccountProfile {
    pub id: AccountId,
    pub username: String,
    pub display_name: String,
    pub user_id: u64,
    pub avatar_hash: Option<[u8; 32]>,
    pub tags: SmallVec<[AccountTag; 4]>,
    pub is_guarded: bool,
    pub preferred_region: Option<RegionCode>,
    pub default_mod_profile_id: Option<ProfileId>,
    pub last_played_at_unix: Option<i64>,
    pub auth_state: AuthState,
}

impl AccountProfile {
    /// Creates a metadata-only profile from user-confirmed values.
    pub fn new(username: String, display_name: String, user_id: u64) -> Self {
        Self {
            id: Uuid::now_v7(),
            username,
            display_name,
            user_id,
            avatar_hash: None,
            tags: SmallVec::new(),
            is_guarded: false,
            preferred_region: None,
            default_mod_profile_id: None,
            last_played_at_unix: None,
            auth_state: AuthState::ManualVerificationRequired,
        }
    }
}
