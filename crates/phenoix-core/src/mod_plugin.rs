use serde::{Deserialize, Serialize};
use serde_json::Value;
use thiserror::Error;

/// Capability tier declared by every built-in feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModTier {
    /// Only uses documented launcher orchestration and Phenoix-owned files.
    LauncherManaged,
    /// Runs out of process and uses documented Windows facilities.
    ExternalCompanion,
    /// Disabled unless the user explicitly acknowledges a local Studio/test-only warning.
    DevSandboxOnly,
}

/// Validated JSON configuration for a feature.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct ModConfig(pub Value);

/// Read-only context supplied to a feature during launch preparation.
#[derive(Debug, Clone)]
pub struct LaunchContext {
    pub account_id: uuid::Uuid,
    pub place_id: Option<u64>,
    pub official_client_uri: Option<String>,
    pub data_root: std::path::PathBuf,
}

/// Description shown in the feature library.
#[derive(Debug, Clone, Copy)]
pub struct ModDescriptor {
    pub id: &'static str,
    pub name: &'static str,
    pub version: &'static str,
    pub tier: ModTier,
    pub conflicts_with: &'static [&'static str],
}

/// Errors returned by a feature; messages must never contain secrets.
#[derive(Debug, Error)]
pub enum ModError {
    #[error("invalid configuration for {mod_id}: {reason}")]
    InvalidConfig {
        mod_id: &'static str,
        reason: &'static str,
    },
    #[error("feature {mod_id} is not permitted in this environment")]
    TierDenied { mod_id: &'static str },
    #[error("feature {mod_id} conflicts with {other}")]
    Conflict {
        mod_id: &'static str,
        other: &'static str,
    },
    #[error("feature {mod_id} could not prepare its Phenoix-owned resources")]
    PreparationFailed { mod_id: &'static str },
}

/// A reversible operation may affect Phenoix-owned data only, never Roblox client files.
#[derive(Debug, Clone)]
pub enum UndoRecord {
    RestoreFile {
        destination: std::path::PathBuf,
        backup: std::path::PathBuf,
    },
    RemoveCreatedFile {
        path: std::path::PathBuf,
    },
}

/// Receives rollback records from features while a launch transaction is being prepared.
pub trait TransactionSink {
    fn register_undo(&mut self, record: UndoRecord) -> Result<(), ModError>;
}

/// A built-in feature. Implementations may not inject into or modify Roblox.
pub trait ModPlugin: Send + Sync {
    fn descriptor(&self) -> &'static ModDescriptor;

    fn validate(&self, ctx: &LaunchContext, cfg: &ModConfig) -> Result<(), ModError>;

    /// Prepares only Phenoix-owned configuration or external companion state.
    fn apply_pre_launch(
        &self,
        ctx: &LaunchContext,
        cfg: &ModConfig,
        transaction: &mut dyn TransactionSink,
    ) -> Result<(), ModError>;

    /// Receives process metadata only; implementations must not open the process for memory access.
    fn on_process_spawned(&self, pid: u32, cfg: &ModConfig) -> Result<(), ModError>;

    fn on_process_exit(&self, exit_code: Option<u32>, cfg: &ModConfig) -> Result<(), ModError>;
}
