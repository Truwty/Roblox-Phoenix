#![forbid(unsafe_code)]

//! Schemas embedded into the executable. The corresponding editable sources live in /schemas.

pub static EMBEDDED_SCHEMAS: [(&str, &[u8]); 12] = [
    (
        "frame_pacer",
        include_bytes!("../../../schemas/mods/frame_pacer.schema.json"),
    ),
    (
        "asset_pack_manager",
        include_bytes!("../../../schemas/mods/asset_pack_manager.schema.json"),
    ),
    (
        "fflag_catalog",
        include_bytes!("../../../schemas/mods/fflag_catalog.schema.json"),
    ),
    (
        "audio_bus",
        include_bytes!("../../../schemas/mods/audio_bus.schema.json"),
    ),
    (
        "screenshot_effects",
        include_bytes!("../../../schemas/mods/screenshot_effects.schema.json"),
    ),
    (
        "input_guard",
        include_bytes!("../../../schemas/mods/input_guard.schema.json"),
    ),
    (
        "presence_sanitiser",
        include_bytes!("../../../schemas/mods/presence_sanitiser.schema.json"),
    ),
    (
        "screenshot_vault",
        include_bytes!("../../../schemas/mods/screenshot_vault.schema.json"),
    ),
    (
        "network_helper",
        include_bytes!("../../../schemas/mods/network_helper.schema.json"),
    ),
    (
        "crash_forensics",
        include_bytes!("../../../schemas/mods/crash_forensics.schema.json"),
    ),
    (
        "ram_manager",
        include_bytes!("../../../schemas/mods/ram_manager.schema.json"),
    ),
    (
        "modpack_profiles",
        include_bytes!("../../../schemas/mods/modpack_profiles.schema.json"),
    ),
];

pub fn embedded_schemas() -> &'static [(&'static str, &'static [u8])] {
    &EMBEDDED_SCHEMAS
}
