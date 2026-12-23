#![forbid(unsafe_code)]

//! Navigation model for the native Phoinex shell.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Section {
    #[default]
    Home,
    Profiles,
    Accounts,
    Communities,
    Destinations,
    Monitor,
    Modules,
    Configuration,
    Screenshots,
    Diagnostics,
    Settings,
}

impl Section {
    pub const fn title(self) -> &'static str {
        match self {
            Self::Home => "Launchpad",
            Self::Profiles => "Games",
            Self::Accounts => "Accounts",
            Self::Communities => "Communities",
            Self::Destinations => "Destinations",
            Self::Monitor => "Process monitor",
            Self::Modules => "Feature library",
            Self::Configuration => "Feature configuration",
            Self::Screenshots => "Screenshot Vault",
            Self::Diagnostics => "Diagnostics",
            Self::Settings => "Settings",
        }
    }
}
