#![forbid(unsafe_code)]

//! Embedded JSON Schema catalogue and bounded validator for feature configurations.
//! Implements the Draft 2020-12 keywords used by the checked-in feature schemas.

use serde_json::Value;
use thiserror::Error;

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

#[derive(Debug, Error)]
pub enum SchemaValidationError {
    #[error("unknown feature schema: {0}")]
    UnknownFeature(String),
    #[error("embedded schema is malformed: {0}")]
    InvalidSchema(#[from] serde_json::Error),
    #[error("configuration is invalid at {0}")]
    InvalidValue(String),
}

pub fn embedded_schemas() -> &'static [(&'static str, &'static [u8])] {
    &EMBEDDED_SCHEMAS
}

pub fn validate_config(feature_id: &str, config: &Value) -> Result<(), SchemaValidationError> {
    let bytes = schema_bytes(feature_id)?;
    let schema: Value = serde_json::from_slice(bytes)?;
    validate_value(&schema, config, "$")?;
    validate_safety_invariants(feature_id, config)
}

pub fn default_config(feature_id: &str) -> Result<Value, SchemaValidationError> {
    let bytes = schema_bytes(feature_id)?;
    let schema: Value = serde_json::from_slice(bytes)?;
    let mut defaults = serde_json::Map::new();
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        for (name, property) in properties {
            if let Some(default) = property.get("default") {
                defaults.insert(name.clone(), default.clone());
            }
        }
    }
    let result = Value::Object(defaults);
    validate_config(feature_id, &result)?;
    Ok(result)
}

fn schema_bytes(feature_id: &str) -> Result<&'static [u8], SchemaValidationError> {
    EMBEDDED_SCHEMAS
        .iter()
        .find(|(id, _)| *id == feature_id)
        .map(|(_, bytes)| *bytes)
        .ok_or_else(|| SchemaValidationError::UnknownFeature(feature_id.to_owned()))
}

fn validate_value(schema: &Value, value: &Value, path: &str) -> Result<(), SchemaValidationError> {
    if let Some(expected) = schema.get("type") {
        if !matches_type(expected, value) {
            return invalid(path);
        }
    }
    if let Some(constant) = schema.get("const") {
        if constant != value {
            return invalid(path);
        }
    }
    if let Some(enumeration) = schema.get("enum").and_then(Value::as_array) {
        if !enumeration.contains(value) {
            return invalid(path);
        }
    }

    if let Some(required) = schema.get("required").and_then(Value::as_array) {
        let object = value.as_object().ok_or_else(|| invalid_path(path))?;
        for key in required.iter().filter_map(Value::as_str) {
            if !object.contains_key(key) {
                return invalid(&format!("{path}.{key}"));
            }
        }
    }
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        let object = value.as_object().ok_or_else(|| invalid_path(path))?;
        for (key, property_schema) in properties {
            if let Some(property_value) = object.get(key) {
                validate_value(property_schema, property_value, &format!("{path}.{key}"))?;
            }
        }
        if schema.get("additionalProperties") == Some(&Value::Bool(false)) {
            for key in object.keys() {
                if !properties.contains_key(key) {
                    return invalid(&format!("{path}.{key}"));
                }
            }
        }
    }

    if let Some(minimum) = schema.get("minimum").and_then(Value::as_f64) {
        if value.as_f64().is_some_and(|actual| actual < minimum) {
            return invalid(path);
        }
    }
    if let Some(maximum) = schema.get("maximum").and_then(Value::as_f64) {
        if value.as_f64().is_some_and(|actual| actual > maximum) {
            return invalid(path);
        }
    }

    if let Some(text) = value.as_str() {
        if schema
            .get("minLength")
            .and_then(Value::as_u64)
            .is_some_and(|min| text.chars().count() < min as usize)
            || schema
                .get("maxLength")
                .and_then(Value::as_u64)
                .is_some_and(|max| text.chars().count() > max as usize)
        {
            return invalid(path);
        }
        if schema.get("pattern").and_then(Value::as_str).is_some() && !valid_host_pattern(text) {
            return invalid(path);
        }
    }

    if let Some(array) = value.as_array() {
        if schema
            .get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|min| array.len() < min as usize)
            || schema
                .get("maxItems")
                .and_then(Value::as_u64)
                .is_some_and(|max| array.len() > max as usize)
        {
            return invalid(path);
        }
        if schema.get("uniqueItems") == Some(&Value::Bool(true)) {
            for (index, item) in array.iter().enumerate() {
                if array[..index].contains(item) {
                    return invalid(path);
                }
            }
        }
        if let Some(item_schema) = schema.get("items") {
            for (index, item) in array.iter().enumerate() {
                validate_value(item_schema, item, &format!("{path}[{index}]"))?;
            }
        }
    }

    if let Some(all_of) = schema.get("allOf").and_then(Value::as_array) {
        for sub_schema in all_of {
            validate_value(sub_schema, value, path)?;
        }
    }
    if let (Some(condition), Some(then_schema)) = (schema.get("if"), schema.get("then")) {
        if validate_value(condition, value, path).is_ok() {
            validate_value(then_schema, value, path)?;
        }
    }
    Ok(())
}

fn matches_type(expected: &Value, value: &Value) -> bool {
    let check = |name: &str| match name {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "integer" => value.as_i64().is_some() || value.as_u64().is_some(),
        "number" => value.is_number(),
        "null" => value.is_null(),
        _ => false,
    };
    if let Some(name) = expected.as_str() {
        return check(name);
    }
    expected
        .as_array()
        .is_some_and(|names| names.iter().filter_map(Value::as_str).any(check))
}

// The project's only pattern constraint is the hostname allowlist syntax used by Network Helper.
fn valid_host_pattern(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 253
        && value.split('.').all(|label| {
            !label.is_empty()
                && label.len() <= 63
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        })
}

fn validate_safety_invariants(
    feature_id: &str,
    config: &Value,
) -> Result<(), SchemaValidationError> {
    let forbidden_true: &[&str] = match feature_id {
        "fflag_catalog" => &["writes_to_roblox"],
        "network_helper" => &["auto_hop"],
        "crash_forensics" => &["collect_hwid", "collect_auth_cookies"],
        "input_guard" => &["record_key_events"],
        "screenshot_vault" => &["delete_originals"],
        "modpack_profiles" => &["allow_executable_payloads"],
        _ => &[],
    };
    for key in forbidden_true {
        if config.get(*key) == Some(&Value::Bool(true)) {
            return invalid(&format!("$.{key}"));
        }
    }
    if feature_id == "presence_sanitiser" {
        let application_id = config
            .get("application_id")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !application_id.is_empty()
            && (!(17..=20).contains(&application_id.len())
                || !application_id.bytes().all(|byte| byte.is_ascii_digit()))
        {
            return invalid("$.application_id");
        }
    }
    if feature_id == "screenshot_effects"
        && config.get("preserve_original") == Some(&Value::Bool(false))
    {
        return invalid("$.preserve_original");
    }
    if feature_id == "input_guard"
        && config.get("suppress_windows_key") == Some(&Value::Bool(true))
        && (config.get("foreground_scope_only") != Some(&Value::Bool(true))
            || config.get("acknowledge_accessibility_warning") != Some(&Value::Bool(true)))
    {
        return invalid("$.foreground_scope_only");
    }
    Ok(())
}

fn invalid<T>(path: &str) -> Result<T, SchemaValidationError> {
    Err(invalid_path(path))
}

fn invalid_path(path: &str) -> SchemaValidationError {
    SchemaValidationError::InvalidValue(path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_defaults_validate_for_all_features() {
        for (feature_id, _) in EMBEDDED_SCHEMAS {
            let defaults = default_config(feature_id).expect("defaults exist");
            validate_config(feature_id, &defaults).expect("schema defaults validate");
        }
    }

    #[test]
    fn presence_application_id_is_optional_but_numeric_when_set() {
        let mut config = default_config("presence_sanitiser").expect("defaults");
        assert_eq!(config["application_id"].as_str(), Some(""));
        validate_config("presence_sanitiser", &config).expect("empty optional ID");

        config["application_id"] = Value::String("12345678901234567".to_owned());
        validate_config("presence_sanitiser", &config).expect("valid numeric ID");

        config["application_id"] = Value::String("1234567890123456x".to_owned());
        assert!(validate_config("presence_sanitiser", &config).is_err());

        config["application_id"] = Value::String("1234567890123456".to_owned());
        assert!(validate_config("presence_sanitiser", &config).is_err());
    }

    #[test]
    fn frame_pacer_rejects_unknown_fields_and_invalid_enums() {
        let valid = default_config("frame_pacer").expect("defaults");
        validate_config("frame_pacer", &valid).expect("valid");
        let mut invalid_enum = valid.clone();
        invalid_enum["target_fps"] = Value::from(99);
        assert!(validate_config("frame_pacer", &invalid_enum).is_err());

        let mut unknown = valid;
        unknown["write_flags"] = Value::Bool(true);
        assert!(validate_config("frame_pacer", &unknown).is_err());
    }

    #[test]
    fn safety_invariants_reject_dangerous_options() {
        let mut crash = default_config("crash_forensics").expect("defaults");
        crash["collect_hwid"] = Value::Bool(true);
        assert!(validate_config("crash_forensics", &crash).is_err());

        let mut network = default_config("network_helper").expect("defaults");
        network["auto_hop"] = Value::Bool(true);
        assert!(validate_config("network_helper", &network).is_err());

        let mut packs = default_config("modpack_profiles").expect("defaults");
        packs["allow_executable_payloads"] = Value::Bool(true);
        assert!(validate_config("modpack_profiles", &packs).is_err());
    }

    #[test]
    fn screenshot_vault_accepts_null_directory() {
        let config = default_config("screenshot_vault").expect("defaults");
        validate_config("screenshot_vault", &config).expect("null optional path");
    }
}
