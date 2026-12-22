#![forbid(unsafe_code)]

//! Built-in features are statically registered. Imported packs cannot add executable code.

pub mod schemas;

use phenoix_core::{ModDescriptor, ModTier};

pub static BUILT_INS: [ModDescriptor; 12] = [
    ModDescriptor { id: "frame_pacer", name: "Frame Pacer", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "asset_pack_manager", name: "Phenoix Asset Pack Manager", version: "1.0.0", tier: ModTier::LauncherManaged, conflicts_with: &[] },
    ModDescriptor { id: "fflag_catalog", name: "FFlag Catalogue", version: "1.0.0", tier: ModTier::LauncherManaged, conflicts_with: &[] },
    ModDescriptor { id: "audio_bus", name: "Audio Bus", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "screenshot_effects", name: "Screenshot Effects", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "input_guard", name: "Input Guard", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "presence_sanitiser", name: "Presence Sanitiser", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "screenshot_vault", name: "Screenshot Vault", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "network_helper", name: "Network Helper", version: "1.0.0", tier: ModTier::LauncherManaged, conflicts_with: &[] },
    ModDescriptor { id: "crash_forensics", name: "Crash Forensics", version: "1.0.0", tier: ModTier::LauncherManaged, conflicts_with: &[] },
    ModDescriptor { id: "ram_manager", name: "RAM Parker", version: "1.0.0", tier: ModTier::ExternalCompanion, conflicts_with: &[] },
    ModDescriptor { id: "modpack_profiles", name: "Modpack Profiles", version: "1.0.0", tier: ModTier::LauncherManaged, conflicts_with: &[] },
];

pub fn built_in_features() -> &'static [ModDescriptor] {
    &BUILT_INS
}

pub fn find_feature(id: &str) -> Option<&'static ModDescriptor> {
    BUILT_INS.iter().find(|item| item.id == id)
}
