#![forbid(unsafe_code)]

//! Read-only comparison of JSON snapshots explicitly selected by the user.
//! This module never locates, reads or writes Roblox client configuration automatically.

use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};
use thiserror::Error;

pub const MAX_SNAPSHOT_BYTES: u64 = 2 * 1024 * 1024;
pub const MAX_SNAPSHOT_KEYS: usize = 25_000;
pub const MAX_DIFF_ENTRIES: usize = 500;

#[derive(Debug, Error)]
pub enum SnapshotError {
    #[error("snapshot file could not be read")]
    Io(#[from] std::io::Error),
    #[error("snapshot is larger than the 2 MiB import limit")]
    TooLarge,
    #[error("snapshot is not a JSON object")]
    NotObject,
    #[error("snapshot JSON is malformed")]
    InvalidJson(#[from] serde_json::Error),
    #[error("snapshot contains too many keys")]
    TooManyKeys,
    #[error("snapshot contains an invalid key or non-scalar value")]
    InvalidEntry,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Removed,
    Changed,
}

#[derive(Debug, Clone)]
pub struct FlagChange {
    pub key: String,
    pub kind: ChangeKind,
    pub before: Option<Value>,
    pub after: Option<Value>,
}

#[derive(Debug, Clone)]
pub struct SnapshotDiff {
    pub changes: Vec<FlagChange>,
    pub total_changes: usize,
    pub truncated: bool,
}

/// Loads a single JSON object containing only bounded scalar values.
pub fn load_snapshot(path: &Path) -> Result<BTreeMap<String, Value>, SnapshotError> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(SnapshotError::NotObject);
    }
    if metadata.len() > MAX_SNAPSHOT_BYTES {
        return Err(SnapshotError::TooLarge);
    }
    let bytes = fs::read(path)?;
    if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
        return Err(SnapshotError::TooLarge);
    }

    let value: Value = serde_json::from_slice(&bytes)?;
    let object = value.as_object().ok_or(SnapshotError::NotObject)?;
    if object.len() > MAX_SNAPSHOT_KEYS {
        return Err(SnapshotError::TooManyKeys);
    }

    let mut snapshot = BTreeMap::new();
    for (key, value) in object {
        if key.is_empty()
            || key.len() > 256
            || key.chars().any(char::is_control)
            || !(value.is_string() || value.is_number() || value.is_boolean() || value.is_null())
        {
            return Err(SnapshotError::InvalidEntry);
        }
        if value.as_str().is_some_and(|text| text.len() > 4096) {
            return Err(SnapshotError::InvalidEntry);
        }
        snapshot.insert(key.clone(), value.clone());
    }
    Ok(snapshot)
}

/// Compares two explicitly selected snapshots, returning at most 500 rows for the UI.
pub fn compare_files(left: &Path, right: &Path) -> Result<SnapshotDiff, SnapshotError> {
    let before = load_snapshot(left)?;
    let after = load_snapshot(right)?;
    Ok(compare_snapshots(&before, &after))
}

pub fn compare_snapshots(
    before: &BTreeMap<String, Value>,
    after: &BTreeMap<String, Value>,
) -> SnapshotDiff {
    let keys: BTreeSet<&String> = before.keys().chain(after.keys()).collect();
    let mut changes = Vec::new();
    let mut total_changes = 0usize;

    for key in keys {
        let old = before.get(key);
        let new = after.get(key);
        let kind = match (old, new) {
            (None, Some(_)) => Some(ChangeKind::Added),
            (Some(_), None) => Some(ChangeKind::Removed),
            (Some(old), Some(new)) if old != new => Some(ChangeKind::Changed),
            _ => None,
        };
        if let Some(kind) = kind {
            total_changes += 1;
            if changes.len() < MAX_DIFF_ENTRIES {
                changes.push(FlagChange {
                    key: key.clone(),
                    kind,
                    before: old.cloned(),
                    after: new.cloned(),
                });
            }
        }
    }

    SnapshotDiff {
        truncated: total_changes > changes.len(),
        total_changes,
        changes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_path(label: &str) -> std::path::PathBuf {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!("phenoix-fflag-{label}-{stamp}.json"))
    }

    #[test]
    fn detects_added_removed_and_changed_keys() {
        let mut before = BTreeMap::new();
        before.insert("Keep".to_owned(), Value::Bool(true));
        before.insert("Remove".to_owned(), Value::from(10));
        before.insert("Change".to_owned(), Value::from(30));

        let mut after = BTreeMap::new();
        after.insert("Keep".to_owned(), Value::Bool(true));
        after.insert("Add".to_owned(), Value::from(20));
        after.insert("Change".to_owned(), Value::from(40));

        let diff = compare_snapshots(&before, &after);
        assert_eq!(diff.total_changes, 3);
        assert!(
            diff.changes
                .iter()
                .any(|item| item.key == "Add" && item.kind == ChangeKind::Added)
        );
        assert!(
            diff.changes
                .iter()
                .any(|item| item.key == "Remove" && item.kind == ChangeKind::Removed)
        );
        assert!(
            diff.changes
                .iter()
                .any(|item| item.key == "Change" && item.kind == ChangeKind::Changed)
        );
    }

    #[test]
    fn snapshot_import_rejects_nested_values_and_non_objects() {
        let path = temp_path("nested");
        fs::write(&path, br#"{"Nested":{"key":"value"}}"#).expect("write nested");
        assert!(matches!(
            load_snapshot(&path),
            Err(SnapshotError::InvalidEntry)
        ));
        fs::write(&path, br#"["not","an","object"]"#).expect("write array");
        assert!(matches!(
            load_snapshot(&path),
            Err(SnapshotError::NotObject)
        ));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn snapshot_import_accepts_scalar_json_values() {
        let path = temp_path("valid");
        fs::write(
            &path,
            br#"{"Bool":true,"Number":120,"Text":"safe","Null":null}"#,
        )
        .expect("write");
        let parsed = load_snapshot(&path).expect("parse");
        assert_eq!(parsed.len(), 4);
        let _ = fs::remove_file(path);
    }
}
