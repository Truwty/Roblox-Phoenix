#![forbid(unsafe_code)]

//! Built-in features are statically registered. Imported packs cannot add executable code.

pub mod fflag;
pub mod network;
pub mod packs;
pub mod schemas;
pub mod screenshot_effects;

use phenoix_core::{ModDescriptor, ModTier};

pub static BUILT_INS: [ModDescriptor; 12] = [
    ModDescriptor {
        id: "frame_pacer",
        name: "Frame Pacer",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "asset_pack_manager",
        name: "Phenoix Asset Pack Manager",
        version: "1.0.0",
        tier: ModTier::LauncherManaged,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "fflag_catalog",
        name: "FFlag Catalogue",
        version: "1.0.0",
        tier: ModTier::LauncherManaged,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "audio_bus",
        name: "Audio Bus",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "screenshot_effects",
        name: "Screenshot Effects",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "input_guard",
        name: "Input Guard",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "presence_sanitiser",
        name: "Presence Sanitiser",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "screenshot_vault",
        name: "Screenshot Vault",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "network_helper",
        name: "Network Helper",
        version: "1.0.0",
        tier: ModTier::LauncherManaged,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "crash_forensics",
        name: "Crash Forensics",
        version: "1.0.0",
        tier: ModTier::LauncherManaged,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "ram_manager",
        name: "RAM Parker",
        version: "1.0.0",
        tier: ModTier::ExternalCompanion,
        conflicts_with: &[],
    },
    ModDescriptor {
        id: "modpack_profiles",
        name: "Modpack Profiles",
        version: "1.0.0",
        tier: ModTier::LauncherManaged,
        conflicts_with: &[],
    },
];

pub fn built_in_features() -> &'static [ModDescriptor] {
    &BUILT_INS
}

pub fn find_feature(id: &str) -> Option<&'static ModDescriptor> {
    BUILT_INS.iter().find(|item| item.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_builtin_features_have_a_valid_embedded_schema() {
        assert_eq!(BUILT_INS.len(), schemas::embedded_schemas().len());
        for descriptor in BUILT_INS {
            let bytes = schemas::embedded_schemas()
                .iter()
                .find(|(id, _)| *id == descriptor.id)
                .map(|(_, bytes)| *bytes)
                .expect("schema exists for every built-in descriptor");
            let schema: serde_json::Value =
                serde_json::from_slice(bytes).expect("schema must be valid JSON");
            assert_eq!(
                schema.get("$schema").and_then(serde_json::Value::as_str),
                Some("https://json-schema.org/draft/2020-12/schema")
            );
            assert_eq!(
                schema
                    .get("additionalProperties")
                    .and_then(serde_json::Value::as_bool),
                Some(false)
            );
        }
    }

    #[test]
    fn every_feature_id_is_unique() {
        for (index, descriptor) in BUILT_INS.iter().enumerate() {
            assert!(
                !BUILT_INS[index + 1..]
                    .iter()
                    .any(|other| other.id == descriptor.id)
            );
        }
    }
}
