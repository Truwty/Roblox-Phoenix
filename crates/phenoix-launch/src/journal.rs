#![forbid(unsafe_code)]

//! Crash-recoverable directory installs restricted to Phenoix-owned storage.
//!
//! A journal is flushed before the old directory is moved. A separate committed marker is
//! created only after the staged directory is in place. If the process stops before that marker,
//! startup recovery restores the previous directory (or removes an uncommitted first install).

use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Component, Path, PathBuf},
};
use thiserror::Error;
use uuid::Uuid;

const JOURNAL_DIRECTORY: &str = ".phenoix-transactions";
const MAX_FILES: usize = 129;
const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
const MAX_TOTAL_BYTES: u64 = 16 * 1024 * 1024 + 64 * 1024;
const MAX_JOURNAL_BYTES: u64 = 64 * 1024;
const MAX_PENDING_TRANSACTIONS: usize = 256;

#[derive(Debug, Clone)]
pub struct TransactionFile {
    pub path: String,
    pub contents: Vec<u8>,
}

impl TransactionFile {
    pub fn new(path: impl Into<String>, contents: impl Into<Vec<u8>>) -> Self {
        Self {
            path: path.into(),
            contents: contents.into(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DirectoryInstall {
    pub destination: PathBuf,
    /// The previous directory is retained here after a successful replacement.
    pub backup_path: Option<PathBuf>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct RecoveryReport {
    pub rolled_back: usize,
    pub finalized: usize,
}

#[derive(Debug, Error)]
pub enum TransactionError {
    #[error("transaction storage could not be read or written")]
    Io(#[from] io::Error),
    #[error("transaction journal is malformed or unsupported")]
    Json(#[from] serde_json::Error),
    #[error("transaction journal fields are invalid")]
    InvalidJournal,
    #[error("transaction area is not permitted")]
    InvalidArea,
    #[error("transaction identifier is invalid")]
    InvalidIdentifier,
    #[error("transaction file path is unsafe")]
    InvalidPath,
    #[error("transaction contains duplicate file paths")]
    DuplicatePath,
    #[error("transaction has too many files")]
    TooManyFiles,
    #[error("transaction exceeds the 16 MiB data limit")]
    TooLarge,
    #[error("transaction destination is not a real directory")]
    UnsafeDestination,
    #[error("an interrupted transaction has lost its required backup")]
    MissingBackup,
    #[error("transaction rollback failed; the journal has been retained for recovery")]
    RecoveryFailed,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct JournalRecord {
    format_version: u32,
    transaction_id: String,
    area: String,
    name: String,
    staging_name: String,
    backup_name: Option<String>,
    had_destination: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum RecoveryAction {
    RolledBack,
    Finalized,
}

/// Installs a complete directory by staging all files, journalling the intended swap, and then
/// renaming the previous destination to a uniquely named backup before moving the staged folder.
///
/// The area is deliberately restricted to themes and modpacks. The name must be a lowercase
/// Phenoix pack identifier. The function never accepts Roblox installation paths.
pub fn install_directory_transactionally(
    data_root: &Path,
    area: &str,
    name: &str,
    files: &[TransactionFile],
) -> Result<DirectoryInstall, TransactionError> {
    validate_area(area)?;
    validate_identifier(name)?;
    validate_files(files)?;

    fs::create_dir_all(data_root)?;
    let root = fs::canonicalize(data_root)?;
    let area_path = ensure_child_directory(&root, area)?;
    let journal_directory = ensure_child_directory(&root, JOURNAL_DIRECTORY)?;
    let destination = area_path.join(name);
    let had_destination = existing_directory(&destination)?;
    let transaction_id = Uuid::now_v7().to_string();
    let staging_name = format!(".stage-{transaction_id}");
    let backup_name = had_destination.then(|| format!(".backup-{name}-{transaction_id}"));
    let staging = area_path.join(&staging_name);
    let backup = backup_name.as_ref().map(|value| area_path.join(value));

    fs::create_dir(&staging)?;
    if let Err(error) = write_staged_files(&staging, files) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    let record = JournalRecord {
        format_version: 1,
        transaction_id: transaction_id.clone(),
        area: area.to_owned(),
        name: name.to_owned(),
        staging_name,
        backup_name,
        had_destination,
    };
    let record_path = journal_directory.join(format!("{transaction_id}.json"));
    let marker_path = journal_directory.join(format!("{transaction_id}.committed"));

    if let Err(error) = persist_new_journal(&record_path, &record) {
        let _ = fs::remove_dir_all(&staging);
        return Err(error);
    }

    if had_destination {
        let Some(backup_path) = backup.as_ref() else {
            let _ = recover_record(&root, &journal_directory, &record_path, &record);
            return Err(TransactionError::InvalidJournal);
        };
        if let Err(error) = fs::rename(&destination, backup_path) {
            let rollback = recover_record(&root, &journal_directory, &record_path, &record);
            return match rollback {
                Ok(_) => Err(TransactionError::Io(error)),
                Err(_) => Err(TransactionError::RecoveryFailed),
            };
        }
    }

    if let Err(error) = fs::rename(&staging, &destination) {
        let rollback = recover_record(&root, &journal_directory, &record_path, &record);
        return match rollback {
            Ok(_) => Err(TransactionError::Io(error)),
            Err(_) => Err(TransactionError::RecoveryFailed),
        };
    }

    if let Err(error) = sync_parent(&area_path) {
        let rollback = recover_record(&root, &journal_directory, &record_path, &record);
        return match rollback {
            Ok(_) => Err(TransactionError::Io(error)),
            Err(_) => Err(TransactionError::RecoveryFailed),
        };
    }

    if let Err(error) = create_commit_marker(&marker_path) {
        let rollback = recover_record(&root, &journal_directory, &record_path, &record);
        return match rollback {
            Ok(_) => Err(TransactionError::Io(error)),
            Err(_) => Err(TransactionError::RecoveryFailed),
        };
    }

    // The committed marker is the durable decision. Delete the journal first; if the process
    // stops before the marker is removed, startup recovery removes the orphan marker safely.
    if fs::remove_file(&record_path).is_ok() {
        let _ = fs::remove_file(&marker_path);
        let _ = sync_parent(&journal_directory);
    }

    Ok(DirectoryInstall {
        destination,
        backup_path: backup,
    })
}

/// Replays unfinished directory transactions beneath an application's canonical data root.
/// Completed swaps retain their previous directory as a backup; unfinished swaps are rolled back.
pub fn recover_incomplete_transactions(
    data_root: &Path,
) -> Result<RecoveryReport, TransactionError> {
    if !data_root.exists() {
        return Ok(RecoveryReport::default());
    }
    let root = fs::canonicalize(data_root)?;
    let journal_directory = root.join(JOURNAL_DIRECTORY);
    let metadata = match fs::symlink_metadata(&journal_directory) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(RecoveryReport::default());
        }
        Err(error) => return Err(TransactionError::Io(error)),
    };
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(TransactionError::UnsafeDestination);
    }

    let mut journal_files = Vec::new();
    let mut transaction_ids = BTreeSet::new();
    for entry in fs::read_dir(&journal_directory)? {
        let entry = entry?;
        let path = entry.path();
        let file_name = entry.file_name().to_string_lossy().into_owned();
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            return Err(TransactionError::UnsafeDestination);
        }
        if file_name.ends_with(".json") {
            if !file_type.is_file() {
                return Err(TransactionError::InvalidJournal);
            }
            journal_files.push(path);
            if journal_files.len() > MAX_PENDING_TRANSACTIONS {
                return Err(TransactionError::TooManyFiles);
            }
        } else if file_name.ends_with(".tmp") && file_type.is_file() {
            // A temporary journal is created before its first rename. No destination swap can
            // begin until the final JSON file exists, so an abandoned temporary file is safe.
            fs::remove_file(path)?;
        }
    }

    journal_files.sort();
    let mut report = RecoveryReport::default();
    for path in journal_files {
        let metadata = fs::metadata(&path)?;
        if metadata.len() > MAX_JOURNAL_BYTES {
            return Err(TransactionError::InvalidJournal);
        }
        let bytes = fs::read(&path)?;
        let record: JournalRecord = serde_json::from_slice(&bytes)?;
        validate_record(&record, &path)?;
        transaction_ids.insert(record.transaction_id.clone());
        match recover_record(&root, &journal_directory, &path, &record)? {
            RecoveryAction::RolledBack => report.rolled_back += 1,
            RecoveryAction::Finalized => report.finalized += 1,
        }
    }

    // If cleanup stopped after deleting a journal but before deleting its commit marker, remove
    // the marker now. Markers without journals can never authorize a directory operation.
    for entry in fs::read_dir(&journal_directory)? {
        let entry = entry?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if let Some(id) = name.strip_suffix(".committed") {
            if !transaction_ids.contains(id) {
                let metadata = entry.file_type()?;
                if metadata.is_symlink() || !metadata.is_file() {
                    return Err(TransactionError::UnsafeDestination);
                }
                fs::remove_file(entry.path())?;
            }
        }
    }

    Ok(report)
}

fn validate_files(files: &[TransactionFile]) -> Result<(), TransactionError> {
    if files.is_empty() || files.len() > MAX_FILES {
        return Err(TransactionError::TooManyFiles);
    }
    let mut paths = BTreeSet::new();
    let mut total = 0u64;
    for file in files {
        validate_relative_file_path(&file.path)?;
        if !paths.insert(file.path.to_ascii_lowercase()) {
            return Err(TransactionError::DuplicatePath);
        }
        let size = file.contents.len() as u64;
        if size > MAX_FILE_BYTES {
            return Err(TransactionError::TooLarge);
        }
        total = total.saturating_add(size);
        if total > MAX_TOTAL_BYTES {
            return Err(TransactionError::TooLarge);
        }
    }
    Ok(())
}

fn validate_area(area: &str) -> Result<(), TransactionError> {
    if matches!(area, "themes" | "modpacks") {
        Ok(())
    } else {
        Err(TransactionError::InvalidArea)
    }
}

fn validate_identifier(value: &str) -> Result<(), TransactionError> {
    if (2..=64).contains(&value.len())
        && value
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_')
    {
        Ok(())
    } else {
        Err(TransactionError::InvalidIdentifier)
    }
}

fn validate_relative_file_path(value: &str) -> Result<PathBuf, TransactionError> {
    if value.is_empty()
        || value.len() > 240
        || value.starts_with('/')
        || value.ends_with('/')
        || value.contains("//")
        || value.contains('\\')
        || value.contains(':')
        || value.chars().any(char::is_control)
    {
        return Err(TransactionError::InvalidPath);
    }
    let path = Path::new(value);
    let mut count = 0usize;
    for component in path.components() {
        match component {
            Component::Normal(part) if !part.is_empty() => count += 1,
            _ => return Err(TransactionError::InvalidPath),
        }
    }
    if count == 0 {
        return Err(TransactionError::InvalidPath);
    }
    Ok(path.to_path_buf())
}

fn ensure_child_directory(parent: &Path, name: &str) -> Result<PathBuf, TransactionError> {
    if name.is_empty() || name.contains('/') || name.contains('\\') || name.contains(':') {
        return Err(TransactionError::UnsafeDestination);
    }
    let path = parent.join(name);
    match fs::symlink_metadata(&path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(TransactionError::UnsafeDestination);
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => fs::create_dir(&path)?,
        Err(error) => return Err(TransactionError::Io(error)),
    }
    let canonical = fs::canonicalize(&path)?;
    if !canonical.starts_with(parent) || canonical == parent {
        return Err(TransactionError::UnsafeDestination);
    }
    Ok(canonical)
}

fn existing_directory(path: &Path) -> Result<bool, TransactionError> {
    match fs::symlink_metadata(path) {
        Ok(metadata) => {
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                Err(TransactionError::UnsafeDestination)
            } else {
                Ok(true)
            }
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(TransactionError::Io(error)),
    }
}

fn write_staged_files(
    staging: &Path,
    files: &[TransactionFile],
) -> Result<(), TransactionError> {
    for file in files {
        let relative = validate_relative_file_path(&file.path)?;
        let destination = staging.join(relative);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(destination)?;
        output.write_all(&file.contents)?;
        output.sync_all()?;
    }
    sync_parent(staging)?;
    Ok(())
}

fn persist_new_journal(
    path: &Path,
    record: &JournalRecord,
) -> Result<(), TransactionError> {
    let temporary = path.with_extension("json.tmp");
    let contents = serde_json::to_vec(record)?;
    let mut output = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temporary)?;
    output.write_all(&contents)?;
    output.sync_all()?;
    drop(output);
    fs::rename(&temporary, path)?;
    if let Some(parent) = path.parent() {
        sync_parent(parent)?;
    }
    Ok(())
}

fn create_commit_marker(path: &Path) -> io::Result<()> {
    let mut marker = OpenOptions::new().write(true).create_new(true).open(path)?;
    marker.write_all(b"committed\n")?;
    marker.sync_all()
}

fn validate_record(record: &JournalRecord, journal_path: &Path) -> Result<(), TransactionError> {
    validate_area(&record.area)?;
    validate_identifier(&record.name)?;
    Uuid::parse_str(&record.transaction_id).map_err(|_| TransactionError::InvalidIdentifier)?;
    let expected_file = format!("{}.json", record.transaction_id);
    if record.format_version != 1
        || journal_path.file_name().and_then(|name| name.to_str()) != Some(expected_file.as_str())
        || record.staging_name != format!(".stage-{}", record.transaction_id)
    {
        return Err(TransactionError::InvalidJournal);
    }
    match (&record.had_destination, &record.backup_name) {
        (true, Some(name))
            if name == &format!(".backup-{}-{}", record.name, record.transaction_id) => {}
        (false, None) => {}
        _ => return Err(TransactionError::InvalidJournal),
    }
    Ok(())
}

fn recover_record(
    root: &Path,
    journal_directory: &Path,
    journal_path: &Path,
    record: &JournalRecord,
) -> Result<RecoveryAction, TransactionError> {
    let area = ensure_child_directory(root, &record.area)?;
    let destination = area.join(&record.name);
    let staging = area.join(&record.staging_name);
    let backup = record.backup_name.as_ref().map(|name| area.join(name));
    let marker = journal_directory.join(format!("{}.committed", record.transaction_id));
    let committed = match fs::symlink_metadata(&marker) {
        Ok(metadata) if metadata.is_file() && !metadata.file_type().is_symlink() => true,
        Ok(_) => return Err(TransactionError::UnsafeDestination),
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(error) => return Err(TransactionError::Io(error)),
    };

    let action = if committed && existing_directory(&destination)? {
        // The new directory is live; keep the old directory as a user-recoverable backup.
        RecoveryAction::Finalized
    } else if committed {
        // The committed destination has disappeared. Prefer restoring the preserved backup.
        let Some(backup_path) = backup.as_ref() else {
            return Err(TransactionError::MissingBackup);
        };
        if !existing_directory(backup_path)? {
            return Err(TransactionError::MissingBackup);
        }
        if existing_directory(&destination)? {
            fs::remove_dir_all(&destination)?;
        }
        fs::rename(backup_path, &destination)?;
        RecoveryAction::RolledBack
    } else if record.had_destination {
        let Some(backup_path) = backup.as_ref() else {
            return Err(TransactionError::InvalidJournal);
        };
        if existing_directory(backup_path)? {
            if existing_directory(&destination)? {
                fs::remove_dir_all(&destination)?;
            }
            fs::rename(backup_path, &destination)?;
        } else if !existing_directory(&destination)? {
            return Err(TransactionError::MissingBackup);
        }
        RecoveryAction::RolledBack
    } else {
        // For a first install, stage still existing means the destination swap never happened.
        // If stage is gone and the destination exists, it is the uncommitted new directory.
        if !existing_directory(&staging)? && existing_directory(&destination)? {
            fs::remove_dir_all(&destination)?;
        }
        RecoveryAction::RolledBack
    };

    if existing_directory(&staging)? {
        fs::remove_dir_all(&staging)?;
    }
    sync_parent(&area)?;

    fs::remove_file(journal_path)?;
    let _ = fs::remove_file(marker);
    sync_parent(journal_directory)?;
    Ok(action)
}

#[cfg(unix)]
fn sync_parent(path: &Path) -> io::Result<()> {
    File::open(path)?.sync_all()
}

#[cfg(not(unix))]
fn sync_parent(_path: &Path) -> io::Result<()> {
    // Windows directory metadata is flushed by the platform's same-volume rename semantics.
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_root(label: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "phenoix-journal-{label}-{}",
            Uuid::now_v7()
        ));
        fs::create_dir_all(&root).expect("create temporary root");
        root
    }

    fn pending_record(
        transaction_id: &str,
        name: &str,
        had_destination: bool,
    ) -> JournalRecord {
        JournalRecord {
            format_version: 1,
            transaction_id: transaction_id.to_owned(),
            area: "themes".to_owned(),
            name: name.to_owned(),
            staging_name: format!(".stage-{transaction_id}"),
            backup_name: had_destination
                .then(|| format!(".backup-{name}-{transaction_id}")),
            had_destination,
        }
    }

    #[test]
    fn installs_new_directory_and_retains_previous_version_backup() {
        let root = test_root("replace");
        let area = root.join("themes");
        fs::create_dir(&area).expect("create area");
        let destination = area.join("demo-pack");
        fs::create_dir(&destination).expect("create old pack");
        fs::write(destination.join("theme.json"), b"old").expect("write old pack");

        let result = install_directory_transactionally(
            &root,
            "themes",
            "demo-pack",
            &[TransactionFile::new("theme.json", b"new".to_vec())],
        )
        .expect("install transaction");

        assert_eq!(fs::read(result.destination.join("theme.json")).unwrap(), b"new");
        let backup = result.backup_path.expect("previous version backup");
        assert_eq!(fs::read(backup.join("theme.json")).unwrap(), b"old");
        assert_eq!(
            recover_incomplete_transactions(&root).unwrap(),
            RecoveryReport::default()
        );
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn startup_recovery_restores_backup_after_interrupted_swap() {
        let root = test_root("restore");
        let area = root.join("themes");
        fs::create_dir(&area).expect("create area");
        let journal = root.join(JOURNAL_DIRECTORY);
        fs::create_dir(&journal).expect("create journal");
        let id = Uuid::now_v7().to_string();
        let record = pending_record(&id, "demo-pack", true);
        let destination = area.join("demo-pack");
        fs::create_dir(&destination).expect("old destination");
        fs::write(destination.join("theme.json"), b"old").expect("old content");
        let staging = area.join(&record.staging_name);
        fs::create_dir(&staging).expect("stage dir");
        fs::write(staging.join("theme.json"), b"new").expect("new content");
        let backup = area.join(record.backup_name.as_ref().unwrap());
        fs::rename(&destination, &backup).expect("move old to backup");
        fs::rename(&staging, &destination).expect("simulate crash after new directory move");
        let record_path = journal.join(format!("{id}.json"));
        persist_new_journal(&record_path, &record).expect("write pending journal");

        let report = recover_incomplete_transactions(&root).expect("startup recovery");
        assert_eq!(report.rolled_back, 1);
        assert_eq!(fs::read(destination.join("theme.json")).unwrap(), b"old");
        assert!(!backup.exists());
        assert!(!journal.join(format!("{id}.json")).exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn startup_recovery_removes_uncommitted_first_install() {
        let root = test_root("first-install");
        let area = root.join("themes");
        fs::create_dir(&area).expect("create area");
        let journal = root.join(JOURNAL_DIRECTORY);
        fs::create_dir(&journal).expect("create journal");
        let id = Uuid::now_v7().to_string();
        let record = pending_record(&id, "first-pack", false);
        let staging = area.join(&record.staging_name);
        fs::create_dir(&staging).expect("stage dir");
        fs::write(staging.join("theme.json"), b"new").expect("new content");
        let destination = area.join("first-pack");
        fs::rename(&staging, &destination).expect("simulate interrupted first install");
        let record_path = journal.join(format!("{id}.json"));
        persist_new_journal(&record_path, &record).expect("write pending journal");

        let report = recover_incomplete_transactions(&root).expect("startup recovery");
        assert_eq!(report.rolled_back, 1);
        assert!(!destination.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn committed_install_is_kept_and_backup_is_preserved() {
        let root = test_root("committed");
        let area = root.join("themes");
        fs::create_dir(&area).expect("create area");
        let journal = root.join(JOURNAL_DIRECTORY);
        fs::create_dir(&journal).expect("create journal");
        let id = Uuid::now_v7().to_string();
        let record = pending_record(&id, "demo-pack", true);
        let destination = area.join("demo-pack");
        fs::create_dir(&destination).expect("old destination");
        fs::write(destination.join("theme.json"), b"old").expect("old content");
        let backup = area.join(record.backup_name.as_ref().unwrap());
        fs::rename(&destination, &backup).expect("move old to backup");
        let staging = area.join(&record.staging_name);
        fs::create_dir(&staging).expect("stage dir");
        fs::write(staging.join("theme.json"), b"new").expect("new content");
        fs::rename(&staging, &destination).expect("install new directory");
        let record_path = journal.join(format!("{id}.json"));
        persist_new_journal(&record_path, &record).expect("write journal");
        create_commit_marker(&journal.join(format!("{id}.committed"))).expect("commit marker");

        let report = recover_incomplete_transactions(&root).expect("finalize recovery");
        assert_eq!(report.finalized, 1);
        assert_eq!(fs::read(destination.join("theme.json")).unwrap(), b"new");
        assert_eq!(fs::read(backup.join("theme.json")).unwrap(), b"old");
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn unsafe_paths_and_areas_are_rejected_before_writes() {
        let root = test_root("reject");
        assert!(matches!(
            install_directory_transactionally(
                &root,
                "roblox",
                "demo-pack",
                &[TransactionFile::new("theme.json", b"new".to_vec())]
            ),
            Err(TransactionError::InvalidArea)
        ));
        assert!(matches!(
            install_directory_transactionally(
                &root,
                "themes",
                "demo-pack",
                &[TransactionFile::new("../../outside.txt", b"no".to_vec())]
            ),
            Err(TransactionError::InvalidPath)
        ));
        let _ = fs::remove_dir_all(root);
    }
}
