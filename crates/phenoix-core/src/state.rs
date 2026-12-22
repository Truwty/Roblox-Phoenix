use thiserror::Error;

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
    GuardingCheck {
        from: uuid::Uuid,
        to: uuid::Uuid,
    },
    LoadingMetadata {
        from: uuid::Uuid,
        to: uuid::Uuid,
    },
    AwaitingOfficialSignIn {
        from: uuid::Uuid,
        selected: uuid::Uuid,
    },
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

#[derive(Debug, Error, Clone, PartialEq, Eq)]
#[error("illegal state transition")]
pub struct InvalidTransition {
    pub machine: &'static str,
    pub from: String,
    pub to: String,
}

/// Launch state machine with an explicit transition allowlist.
pub struct LaunchStateMachine {
    state: LaunchState,
}

impl Default for LaunchStateMachine {
    fn default() -> Self {
        Self {
            state: LaunchState::Idle,
        }
    }
}

impl LaunchStateMachine {
    pub fn state(&self) -> &LaunchState {
        &self.state
    }

    pub fn transition(&mut self, next: LaunchState) -> Result<(), InvalidTransition> {
        use LaunchState::*;
        let legal = matches!(
            (&self.state, &next),
            (Idle, ValidatingAccount)
                | (ValidatingAccount, ResolvingModpack)
                | (ValidatingAccount, RevertingPhenoixChanges)
                | (ResolvingModpack, PreparingCompanions)
                | (ResolvingModpack, RevertingPhenoixChanges)
                | (PreparingCompanions, SpawningOfficialClient)
                | (PreparingCompanions, RevertingPhenoixChanges)
                | (SpawningOfficialClient, Monitoring)
                | (SpawningOfficialClient, RevertingPhenoixChanges)
                | (Monitoring, RevertingPhenoixChanges)
                | (RevertingPhenoixChanges, Idle)
                | (RevertingPhenoixChanges, Failed(_))
                | (Failed(_), Idle)
        );
        if legal {
            self.state = next;
            Ok(())
        } else {
            Err(InvalidTransition {
                machine: "launch",
                from: format!("{:?}", self.state),
                to: format!("{next:?}"),
            })
        }
    }
}

/// Account-switch state machine. It never reads or writes Roblox authentication state.
pub struct AccountSwitchStateMachine {
    state: AccountSwitchState,
}

impl AccountSwitchStateMachine {
    pub fn new(active: uuid::Uuid) -> Self {
        Self {
            state: AccountSwitchState::Active(active),
        }
    }

    pub fn state(&self) -> &AccountSwitchState {
        &self.state
    }

    pub fn transition(&mut self, next: AccountSwitchState) -> Result<(), InvalidTransition> {
        use AccountSwitchState::*;
        let legal = match (&self.state, &next) {
            (Active(_), GuardingCheck { .. }) => true,
            (
                GuardingCheck {
                    from: old_from,
                    to: old_to,
                },
                LoadingMetadata { from, to },
            ) => old_from == from && old_to == to,
            (GuardingCheck { from, .. }, Active(next_active)) => from == next_active,
            (
                LoadingMetadata {
                    from: old_from,
                    to: old_to,
                },
                AwaitingOfficialSignIn { from, selected },
            ) => old_from == from && old_to == selected,
            (LoadingMetadata { from, .. }, Active(next_active)) => from == next_active,
            (AwaitingOfficialSignIn { from, selected }, Active(next_active)) => {
                from == next_active || selected == next_active
            }
            _ => false,
        };
        if legal {
            self.state = next;
            Ok(())
        } else {
            Err(InvalidTransition {
                machine: "account_switch",
                from: format!("{:?}", self.state),
                to: format!("{next:?}"),
            })
        }
    }
}

/// Update state machine. A successful swap is not accepted until the new process is healthy.
pub struct UpdateStateMachine {
    state: UpdateState,
}

impl Default for UpdateStateMachine {
    fn default() -> Self {
        Self {
            state: UpdateState::Current,
        }
    }
}

impl UpdateStateMachine {
    pub fn state(&self) -> &UpdateState {
        &self.state
    }

    pub fn transition(&mut self, next: UpdateState) -> Result<(), InvalidTransition> {
        use UpdateState::*;
        let legal = matches!(
            (&self.state, &next),
            (Current, Checking)
                | (Checking, Current)
                | (Checking, Downloading)
                | (Checking, Failed(_))
                | (Downloading, Verifying)
                | (Downloading, Failed(_))
                | (Verifying, Staged)
                | (Verifying, Failed(_))
                | (Staged, Swapping)
                | (Staged, Current)
                | (Swapping, Healthy)
                | (Swapping, RolledBack)
                | (Swapping, Failed(_))
                | (Healthy, Current)
                | (RolledBack, Current)
                | (Failed(_), Current)
        );
        if legal {
            self.state = next;
            Ok(())
        } else {
            Err(InvalidTransition {
                machine: "update",
                from: format!("{:?}", self.state),
                to: format!("{next:?}"),
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn launch_rejects_skipping_validation() {
        let mut machine = LaunchStateMachine::default();
        assert!(machine.transition(LaunchState::Monitoring).is_err());
        assert_eq!(machine.state(), &LaunchState::Idle);
    }

    #[test]
    fn account_switch_allows_selected_profile_after_official_sign_in() {
        let original = uuid::Uuid::now_v7();
        let selected = uuid::Uuid::now_v7();
        let mut machine = AccountSwitchStateMachine::new(original);
        machine
            .transition(AccountSwitchState::GuardingCheck {
                from: original,
                to: selected,
            })
            .expect("guard");
        machine
            .transition(AccountSwitchState::LoadingMetadata {
                from: original,
                to: selected,
            })
            .expect("metadata");
        machine
            .transition(AccountSwitchState::AwaitingOfficialSignIn {
                from: original,
                selected,
            })
            .expect("official sign-in");
        machine
            .transition(AccountSwitchState::Active(selected))
            .expect("selected profile active");
    }

    #[test]
    fn update_requires_health_after_swap() {
        let mut machine = UpdateStateMachine::default();
        machine.transition(UpdateState::Checking).expect("check");
        machine
            .transition(UpdateState::Downloading)
            .expect("download");
        machine.transition(UpdateState::Verifying).expect("verify");
        machine.transition(UpdateState::Staged).expect("stage");
        machine.transition(UpdateState::Swapping).expect("swap");
        assert!(machine.transition(UpdateState::Current).is_err());
        machine.transition(UpdateState::Healthy).expect("healthy");
    }
}
