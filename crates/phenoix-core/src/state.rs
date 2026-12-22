/// Top-level launch orchestration state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LaunchState {
    Idle,
    ValidatingAccount,
    ResolvingModpack,
    PreparingCompanions,
    SpawningOfficialClient,
    Monitoring,
    RevertingPhenoixChanges,
    Failed(String),
}

/// Account-profile switch state. Switching a Phenoix profile does not switch Roblox credentials.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountSwitchState {
    Active(uuid::Uuid),
    GuardingCheck { from: uuid::Uuid, to: uuid::Uuid },
    LoadingMetadata { from: uuid::Uuid, to: uuid::Uuid },
    AwaitingOfficialSignIn { selected: uuid::Uuid },
}

/// Signed update state.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UpdateState {
    Current,
    Checking,
    Downloading,
    Verifying,
    Staged,
    Swapping,
    Healthy,
    RolledBack,
    Failed(String),
}
