#![forbid(unsafe_code)]

//! Platform-independent product contracts for Roblox Phenoix.

pub mod account;
pub mod mod_plugin;
pub mod state;

pub use account::{AccountProfile, AccountTag, AuthState, RegionCode};
pub use mod_plugin::{
    LaunchContext, ModConfig, ModDescriptor, ModError, ModPlugin, ModTier, TransactionSink,
    UndoRecord,
};
