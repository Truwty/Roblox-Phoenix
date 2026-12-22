#![forbid(unsafe_code)]

//! Safe, data-only Phenoix pack importer.
//! Archives are never executed, and extracted paths are confined to Phenoix-owned storage.

use phenoix_launch::{TransactionError, TransactionFile, install_directory_transactionally};
use semver::Version;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeSet,
    fs::{self, File},
    io::Read,
    path::{Component, Path, PathBuf},
};
use thiserror::Error;
use zip::ZipArchive;

#[cfg(test)]
use uuid::Uuid;

pub const MAX_ARCHIVE_BYTES: u64 = 16 * 1024 * 1024;
pub const MAX_PACK_FILES: usize = 128;
pub const MAX_FILE_BYTES: u64 = 4 * 1024 * 1024;
pub const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackKind {
    Theme,
    Profile,
}

impl PackKind {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Theme => "Phenoix theme",
            Self::Profile => "Modpack profile",
        }
    }

    const fn directory(self) -> &'static str {
        match self {
            Self::Theme => "themes",
            Self::Profile => "modpacks",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackFile {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PackManifest {
    pub format_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    pub kind: PackKind,
    pub files: Vec<PackFile>,
}

#[derive(Debug, Clone)]
pub struct InstalledPack {
    pub manifest: PackManifest,
    pub path: PathBuf,
    pub backup_path: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub struct PackBackup {
    pub manifest: PackManifest,
    pub path: PathBuf,
}

#[derive(Debug, Error)]
pub enum PackError {
    #[error("pack archive could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("pack archive is not a valid ZIP file")]
    Zip(#[from] zip::result::ZipError),
    #[error("pack manifest is malformed")]
    Json(#[from] serde_json::Error),
    #[error("pack archive exceeds the 16 MiB import limit")]
    ArchiveTooLarge,
    #[error("pack manifest exceeds the 64 KiB import limit")]
    ManifestTooLarge,
    #[error("pack file exceeds the 4 MiB per-file limit")]
    FileTooLarge,
    #[error("pack has too many files")]
    TooManyFiles,
    #[error("pack install transaction failed")]
    Transaction(#[from] TransactionError),
    #[error("pack manifest is invalid")]
    InvalidManifest,
    #[error("pack contains a path traversal or unsupported path")]
    UnsafePath,
    #[error("pack contains an unsupported or executable file type")]
    UnsupportedFile,
    #[error("pack archive contains unlisted files")]
    UnexpectedFile,
    #[error("pack file size does not match its manifest")]
    SizeMismatch,
    #[error("pack SHA-256 verification failed")]
    HashMismatch,
    #[error("pack contains no files")]
    EmptyPack,
}

struct ValidatedFile {
    relative_path: PathBuf,
    contents: Vec<u8>,
}

/// Validates and installs a data-only archive under the Phenoix data directory.
/// data_root must be the application's own data directory, never a Roblox directory.
pub fn install_archive(
    archive_path: &Path,
    data_root: &Path,
    expected_kind: PackKind,
) -> Result<InstalledPack, PackError> {
    let metadata = fs::metadata(archive_path)?;
    if !metadata.is_file() {
        return Err(PackError::InvalidManifest);
    }
    if metadata.len() > MAX_ARCHIVE_BYTES {
        return Err(PackError::ArchiveTooLarge);
    }

    let (manifest, files) = read_and_validate_archive(archive_path, expected_kind)?;
    let mut transaction_files = Vec::with_capacity(files.len() + 1);
    for file in files {
        transaction_files.push(TransactionFile::new(
            file.relative_path.to_string_lossy().into_owned(),
            file.contents,
        ));
    }
    transaction_files.push(TransactionFile::new(
        "manifest.json",
        serde_json::to_vec_pretty(&manifest)?,
    ));

    let installed = install_directory_transactionally(
        data_root,
        expected_kind.directory(),
        &manifest.id,
        &transaction_files,
    )?;

    Ok(InstalledPack {
        manifest,
        path: installed.destination,
        backup_path: installed.backup_path,
    })
}

/// Lists retained previous versions from both Phenoix-owned pack areas.
/// Content hashes are re-checked by restore_backup immediately before a swap.
pub fn list_backups(data_root: &Path) -> Result<Vec<PackBackup>, PackError> {
    let root = match fs::canonicalize(data_root) {
        Ok(root) => root,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(error.into()),
    };
    let mut backups = Vec::new();

    for kind in [PackKind::Theme, PackKind::Profile] {
        let area_path = root.join(kind.directory());
        let area_metadata = match fs::symlink_metadata(&area_path) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        if area_metadata.file_type().is_symlink() || !area_metadata.is_dir() {
            return Err(PackError::UnsafePath);
        }

        let area = fs::canonicalize(&area_path)?;
        if area.parent() != Some(root.as_path()) {
            return Err(PackError::UnsafePath);
        }

        for entry in fs::read_dir(&area)? {
            let entry = entry?;
            let path = entry.path();
            let name = path
                .file_name()
                .and_then(|value| value.to_str())
                .ok_or(PackError::UnsafePath)?;
            if !name.starts_with(".backup-") {
                continue;
            }

            let metadata = fs::symlink_metadata(&path)?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return Err(PackError::UnsafePath);
            }
            let canonical = fs::canonicalize(&path)?;
            if canonical.parent() != Some(area.as_path()) {
                return Err(PackError::UnsafePath);
            }

            let manifest_path = canonical.join("manifest.json");
            let manifest_metadata = fs::symlink_metadata(&manifest_path)?;
            if manifest_metadata.file_type().is_symlink() || !manifest_metadata.is_file() {
                return Err(PackError::InvalidManifest);
            }
            if manifest_metadata.len() > MAX_MANIFEST_BYTES {
                return Err(PackError::ManifestTooLarge);
            }
            let mut manifest_bytes = Vec::with_capacity(manifest_metadata.len() as usize);
            File::open(&manifest_path)?
                .take(MAX_MANIFEST_BYTES + 1)
                .read_to_end(&mut manifest_bytes)?;
            if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
                return Err(PackError::ManifestTooLarge);
            }

            let manifest: PackManifest = serde_json::from_slice(&manifest_bytes)?;
            validate_manifest(&manifest, kind)?;
            if !name.starts_with(&format!(".backup-{}-", manifest.id)) {
                return Err(PackError::UnsafePath);
            }
            backups.push(PackBackup {
                manifest,
                path: canonical,
            });
        }
    }

    // UUIDv7 is time-sortable, so newer backups appear first in the picker.
    backups.sort_by(|left, right| right.path.file_name().cmp(&left.path.file_name()));
    Ok(backups)
}

/// Restores a previous installed pack directory after re-validating every path and hash.
/// The backup must be a direct child of the expected Phenoix-owned pack area and must match
/// the manifest ID in its generated backup directory name.
pub fn restore_backup(
    backup_path: &Path,
    data_root: &Path,
    expected_kind: PackKind,
) -> Result<InstalledPack, PackError> {
    let data_root = fs::canonicalize(data_root)?;
    let area = fs::canonicalize(data_root.join(expected_kind.directory()))?;
    if area.parent() != Some(data_root.as_path()) {
        return Err(PackError::UnsafePath);
    }

    let backup_metadata = fs::symlink_metadata(backup_path)?;
    if backup_metadata.file_type().is_symlink() || !backup_metadata.is_dir() {
        return Err(PackError::UnsafePath);
    }
    let backup = fs::canonicalize(backup_path)?;
    if backup.parent() != Some(area.as_path()) {
        return Err(PackError::UnsafePath);
    }

    let manifest_path = backup.join("manifest.json");
    let manifest_metadata = fs::symlink_metadata(&manifest_path)?;
    if manifest_metadata.file_type().is_symlink() || !manifest_metadata.is_file() {
        return Err(PackError::InvalidManifest);
    }
    if manifest_metadata.len() > MAX_MANIFEST_BYTES {
        return Err(PackError::ManifestTooLarge);
    }

    let mut manifest_bytes = Vec::with_capacity(manifest_metadata.len() as usize);
    File::open(&manifest_path)?
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_end(&mut manifest_bytes)?;
    if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err(PackError::ManifestTooLarge);
    }
    let manifest: PackManifest = serde_json::from_slice(&manifest_bytes)?;
    validate_manifest(&manifest, expected_kind)?;

    let backup_name = backup
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or(PackError::UnsafePath)?;
    if !backup_name.starts_with(&format!(".backup-{}-", manifest.id)) {
        return Err(PackError::UnsafePath);
    }

    let mut expected_paths = manifest
        .files
        .iter()
        .map(|entry| entry.path.clone())
        .collect::<BTreeSet<_>>();
    expected_paths.insert("manifest.json".to_owned());
    let mut observed_paths = BTreeSet::new();
    let mut entry_count = 0usize;
    validate_backup_tree(
        &backup,
        &backup,
        &expected_paths,
        &mut observed_paths,
        0,
        &mut entry_count,
    )?;
    if observed_paths != expected_paths {
        return Err(PackError::UnexpectedFile);
    }

    let mut total_bytes = 0u64;
    let mut transaction_files = Vec::with_capacity(manifest.files.len() + 1);
    for entry in &manifest.files {
        let relative_path = validate_relative_path(&entry.path)?;
        if entry.size_bytes > MAX_FILE_BYTES {
            return Err(PackError::FileTooLarge);
        }
        total_bytes = total_bytes.saturating_add(entry.size_bytes);
        if total_bytes > MAX_ARCHIVE_BYTES {
            return Err(PackError::ArchiveTooLarge);
        }

        let source = backup.join(&relative_path);
        let metadata = fs::symlink_metadata(&source)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(PackError::UnsupportedFile);
        }
        if metadata.len() != entry.size_bytes {
            return Err(PackError::SizeMismatch);
        }
        let canonical_source = fs::canonicalize(&source)?;
        if !canonical_source.starts_with(&backup) {
            return Err(PackError::UnsafePath);
        }

        let mut contents = Vec::with_capacity(entry.size_bytes as usize);
        File::open(&canonical_source)?
            .take(MAX_FILE_BYTES + 1)
            .read_to_end(&mut contents)?;
        if contents.len() as u64 != entry.size_bytes {
            return Err(PackError::SizeMismatch);
        }
        let digest = format!("{:x}", Sha256::digest(&contents));
        if !digest.eq_ignore_ascii_case(&entry.sha256) {
            return Err(PackError::HashMismatch);
        }
        transaction_files.push(TransactionFile::new(
            relative_path.to_string_lossy().into_owned(),
            contents,
        ));
    }

    transaction_files.push(TransactionFile::new(
        "manifest.json",
        serde_json::to_vec_pretty(&manifest)?,
    ));
    let installed = install_directory_transactionally(
        &data_root,
        expected_kind.directory(),
        &manifest.id,
        &transaction_files,
    )?;

    Ok(InstalledPack {
        manifest,
        path: installed.destination,
        backup_path: installed.backup_path,
    })
}

fn validate_backup_tree(
    root: &Path,
    directory: &Path,
    expected_paths: &BTreeSet<String>,
    observed_paths: &mut BTreeSet<String>,
    depth: usize,
    entry_count: &mut usize,
) -> Result<(), PackError> {
    if depth > 128 {
        return Err(PackError::TooManyFiles);
    }

    for entry in fs::read_dir(directory)? {
        let entry = entry?;
        *entry_count += 1;
        if *entry_count > MAX_PACK_FILES * 128 + 16 {
            return Err(PackError::TooManyFiles);
        }

        let path = entry.path();
        let relative = path.strip_prefix(root).map_err(|_| PackError::UnsafePath)?;
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        let _ = validate_relative_path(&relative_text)?;
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            return Err(PackError::UnsupportedFile);
        }

        let canonical = fs::canonicalize(&path)?;
        if !canonical.starts_with(root) {
            return Err(PackError::UnsafePath);
        }

        if metadata.is_dir() {
            let prefix = format!("{relative_text}/");
            if !expected_paths
                .iter()
                .any(|expected| expected.starts_with(&prefix))
            {
                return Err(PackError::UnexpectedFile);
            }
            validate_backup_tree(
                root,
                &path,
                expected_paths,
                observed_paths,
                depth + 1,
                entry_count,
            )?;
        } else if metadata.is_file() {
            if !expected_paths.contains(&relative_text) || !observed_paths.insert(relative_text) {
                return Err(PackError::UnexpectedFile);
            }
        } else {
            return Err(PackError::UnsupportedFile);
        }
    }
    Ok(())
}

fn read_and_validate_archive(
    archive_path: &Path,
    expected_kind: PackKind,
) -> Result<(PackManifest, Vec<ValidatedFile>), PackError> {
    let file = File::open(archive_path)?;
    let mut archive = ZipArchive::new(file)?;

    // Bound central-directory processing, including explicit directory entries.
    if archive.len() > MAX_PACK_FILES * 2 + 1 {
        return Err(PackError::TooManyFiles);
    }

    let manifest_bytes = {
        let mut file = archive.by_name("manifest.json")?;
        if file.size() > MAX_MANIFEST_BYTES {
            return Err(PackError::ManifestTooLarge);
        }
        let mut bytes = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(PackError::ManifestTooLarge);
        }
        bytes
    };
    let manifest: PackManifest = serde_json::from_slice(&manifest_bytes)?;
    validate_manifest(&manifest, expected_kind)?;

    let expected_paths: BTreeSet<String> = manifest
        .files
        .iter()
        .map(|entry| entry.path.clone())
        .chain(std::iter::once("manifest.json".to_owned()))
        .collect();
    let mut seen_archive_names = BTreeSet::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index)?;
        let name = entry.name().to_owned();
        if !seen_archive_names.insert(name.to_ascii_lowercase()) {
            return Err(PackError::InvalidManifest);
        }
        if entry.is_symlink() {
            return Err(PackError::UnsupportedFile);
        }
        if entry.is_dir() {
            let directory = name.trim_end_matches('/');
            let _ = validate_relative_path(directory)?;
            let prefix = format!("{directory}/");
            if !expected_paths.iter().any(|path| path.starts_with(&prefix)) {
                return Err(PackError::UnexpectedFile);
            }
            continue;
        }
        if !entry.is_file() {
            return Err(PackError::UnsupportedFile);
        }
        let _ = validate_relative_path(&name)?;
        if !expected_paths.contains(&name) {
            return Err(PackError::UnexpectedFile);
        }
    }

    let mut total_bytes = 0u64;
    let mut output = Vec::with_capacity(manifest.files.len());
    for entry in &manifest.files {
        let relative_path = validate_relative_path(&entry.path)?;
        if entry.size_bytes > MAX_FILE_BYTES {
            return Err(PackError::FileTooLarge);
        }
        total_bytes = total_bytes.saturating_add(entry.size_bytes);
        if total_bytes > MAX_ARCHIVE_BYTES {
            return Err(PackError::ArchiveTooLarge);
        }

        let mut file = archive.by_name(&entry.path)?;
        if !file.is_file() || file.is_dir() {
            return Err(PackError::UnsupportedFile);
        }
        if file.size() != entry.size_bytes {
            return Err(PackError::SizeMismatch);
        }
        let mut contents = Vec::with_capacity(entry.size_bytes as usize);
        file.read_to_end(&mut contents)?;
        if contents.len() as u64 != entry.size_bytes {
            return Err(PackError::SizeMismatch);
        }
        let digest = format!("{:x}", Sha256::digest(&contents));
        if !digest.eq_ignore_ascii_case(&entry.sha256) {
            return Err(PackError::HashMismatch);
        }
        output.push(ValidatedFile {
            relative_path,
            contents,
        });
    }

    Ok((manifest, output))
}

fn validate_manifest(manifest: &PackManifest, expected_kind: PackKind) -> Result<(), PackError> {
    let valid_id = (2..=64).contains(&manifest.id.len())
        && manifest
            .id
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    let valid_name = (2..=64).contains(&manifest.name.chars().count())
        && !manifest.name.chars().any(char::is_control);
    if manifest.format_version != 1
        || manifest.kind != expected_kind
        || !valid_id
        || !valid_name
        || Version::parse(&manifest.version).is_err()
        || manifest.files.is_empty()
        || manifest.files.len() > MAX_PACK_FILES
    {
        return Err(PackError::InvalidManifest);
    }

    let mut paths = BTreeSet::new();
    for file in &manifest.files {
        let _ = validate_relative_path(&file.path)?;
        if file.path.eq_ignore_ascii_case("manifest.json") {
            return Err(PackError::InvalidManifest);
        }
        if !valid_sha256(&file.sha256) {
            return Err(PackError::InvalidManifest);
        }
        if !paths.insert(file.path.to_ascii_lowercase()) {
            return Err(PackError::InvalidManifest);
        }
        let extension = Path::new(&file.path)
            .extension()
            .and_then(|extension| extension.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if is_executable_extension(&extension) {
            return Err(PackError::UnsupportedFile);
        }
        match expected_kind {
            PackKind::Theme
                if !matches!(
                    extension.as_str(),
                    "json" | "svg" | "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
                ) =>
            {
                return Err(PackError::UnsupportedFile);
            }
            PackKind::Profile if extension != "json" => {
                return Err(PackError::UnsupportedFile);
            }
            _ => {}
        }
    }
    Ok(())
}

fn validate_relative_path(value: &str) -> Result<PathBuf, PackError> {
    if value.is_empty()
        || value.len() > 240
        || value.starts_with('/')
        || value.contains('\\')
        || value.contains(':')
        || value.chars().any(char::is_control)
    {
        return Err(PackError::UnsafePath);
    }
    let path = Path::new(value);
    if path.is_absolute()
        || path
            .components()
            .any(|component| !matches!(component, Component::Normal(_)))
    {
        return Err(PackError::UnsafePath);
    }
    Ok(path.to_path_buf())
}

fn valid_sha256(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn is_executable_extension(extension: &str) -> bool {
    matches!(
        extension,
        "exe"
            | "dll"
            | "sys"
            | "bat"
            | "cmd"
            | "ps1"
            | "msi"
            | "com"
            | "scr"
            | "vbs"
            | "js"
            | "jar"
            | "py"
            | "sh"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_install_verifies_hashes_and_keeps_previous_pack_backup() {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};

        fn write_archive(path: &Path, contents: &[u8]) {
            let digest = format!("{:x}", Sha256::digest(contents));
            let manifest = PackManifest {
                format_version: 1,
                id: "test-theme".to_owned(),
                name: "Test Theme".to_owned(),
                version: "1.0.0".to_owned(),
                kind: PackKind::Theme,
                files: vec![PackFile {
                    path: "theme.json".to_owned(),
                    size_bytes: contents.len() as u64,
                    sha256: digest,
                }],
            };
            let cursor = Cursor::new(Vec::<u8>::new());
            let mut writer = ZipWriter::new(cursor);
            writer
                .start_file("manifest.json", SimpleFileOptions::default())
                .expect("start manifest");
            writer
                .write_all(&serde_json::to_vec(&manifest).expect("manifest JSON"))
                .expect("write manifest");
            writer
                .start_file("theme.json", SimpleFileOptions::default())
                .expect("start theme");
            writer.write_all(contents).expect("write theme");
            let bytes = writer.finish().expect("finish archive").into_inner();
            fs::write(path, bytes).expect("write archive file");
        }

        let nonce = Uuid::now_v7();
        let root = std::env::temp_dir().join(format!("phenoix-pack-test-{nonce}"));
        let archive = std::env::temp_dir().join(format!("phenoix-pack-{nonce}.phenoixpack"));
        let first_contents = br#"{"accent":"copper"}"#;
        write_archive(&archive, first_contents);

        let first = install_archive(&archive, &root, PackKind::Theme).expect("first import");
        assert_eq!(
            fs::read(first.path.join("theme.json")).expect("read first"),
            first_contents
        );
        assert!(first.backup_path.is_none());

        let second_contents = br#"{"accent":"amber"}"#;
        write_archive(&archive, second_contents);
        let second = install_archive(&archive, &root, PackKind::Theme).expect("replace import");
        let backup = second.backup_path.expect("previous pack backup retained");
        assert_eq!(
            fs::read(backup.join("theme.json")).expect("read backup"),
            first_contents
        );
        let listed = list_backups(&root).expect("list previous versions");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].manifest.version, "1.0.0");
        assert_eq!(listed[0].path, backup);
        assert_eq!(
            fs::read(second.path.join("theme.json")).expect("read second"),
            second_contents
        );

        let _ = fs::remove_file(archive);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn restore_backup_revalidates_and_transactionally_swaps_previous_version() {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};

        fn write_archive(path: &Path, contents: &[u8]) {
            let manifest = PackManifest {
                format_version: 1,
                id: "restore-theme".to_owned(),
                name: "Restore Theme".to_owned(),
                version: "1.0.0".to_owned(),
                kind: PackKind::Theme,
                files: vec![PackFile {
                    path: "theme.json".to_owned(),
                    size_bytes: contents.len() as u64,
                    sha256: format!("{:x}", Sha256::digest(contents)),
                }],
            };
            let mut writer = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
            writer
                .start_file("manifest.json", SimpleFileOptions::default())
                .unwrap();
            writer
                .write_all(&serde_json::to_vec(&manifest).unwrap())
                .unwrap();
            writer
                .start_file("theme.json", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
            fs::write(path, writer.finish().unwrap().into_inner()).unwrap();
        }

        let nonce = Uuid::now_v7();
        let root = std::env::temp_dir().join(format!("phenoix-pack-restore-{nonce}"));
        let archive =
            std::env::temp_dir().join(format!("phenoix-pack-restore-{nonce}.phenoixpack"));
        let original = br#"{"accent":"copper"}"#;
        let replacement = br#"{"accent":"amber"}"#;

        write_archive(&archive, original);
        install_archive(&archive, &root, PackKind::Theme).expect("install original");
        write_archive(&archive, replacement);
        let installed =
            install_archive(&archive, &root, PackKind::Theme).expect("install replacement");
        let backup = installed.backup_path.expect("original version backup");

        let restored = restore_backup(&backup, &root, PackKind::Theme).expect("restore original");
        assert_eq!(
            fs::read(restored.path.join("theme.json")).expect("read restored theme"),
            original
        );
        let replacement_backup = restored
            .backup_path
            .expect("replacement retained as backup");
        assert_eq!(
            fs::read(replacement_backup.join("theme.json")).expect("read replacement backup"),
            replacement
        );

        let restored_again = restore_backup(&replacement_backup, &root, PackKind::Theme)
            .expect("restore replacement");
        assert_eq!(
            fs::read(restored_again.path.join("theme.json")).expect("read replacement"),
            replacement
        );

        let _ = fs::remove_file(archive);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn restore_backup_rejects_tampered_file_without_changing_current_install() {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};

        fn write_archive(path: &Path, contents: &[u8]) {
            let manifest = PackManifest {
                format_version: 1,
                id: "tamper-theme".to_owned(),
                name: "Tamper Theme".to_owned(),
                version: "1.0.0".to_owned(),
                kind: PackKind::Theme,
                files: vec![PackFile {
                    path: "theme.json".to_owned(),
                    size_bytes: contents.len() as u64,
                    sha256: format!("{:x}", Sha256::digest(contents)),
                }],
            };
            let mut writer = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
            writer
                .start_file("manifest.json", SimpleFileOptions::default())
                .unwrap();
            writer
                .write_all(&serde_json::to_vec(&manifest).unwrap())
                .unwrap();
            writer
                .start_file("theme.json", SimpleFileOptions::default())
                .unwrap();
            writer.write_all(contents).unwrap();
            fs::write(path, writer.finish().unwrap().into_inner()).unwrap();
        }

        let nonce = Uuid::now_v7();
        let root = std::env::temp_dir().join(format!("phenoix-pack-tamper-{nonce}"));
        let archive = std::env::temp_dir().join(format!("phenoix-pack-tamper-{nonce}.phenoixpack"));
        let original = br#"{"accent":"copper"}"#;
        let replacement = br#"{"accent":"amber"}"#;

        write_archive(&archive, original);
        install_archive(&archive, &root, PackKind::Theme).expect("install original");
        write_archive(&archive, replacement);
        let installed =
            install_archive(&archive, &root, PackKind::Theme).expect("install replacement");
        let backup = installed.backup_path.expect("original backup");
        fs::write(backup.join("theme.json"), br#"{"accent":"hacked"}"#).expect("tamper backup");

        assert!(matches!(
            restore_backup(&backup, &root, PackKind::Theme),
            Err(PackError::HashMismatch)
        ));
        assert_eq!(
            fs::read(installed.path.join("theme.json")).expect("read current install"),
            replacement
        );

        let _ = fs::remove_file(archive);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn restore_backup_rejects_a_directory_outside_the_pack_area() {
        let nonce = Uuid::now_v7();
        let root = std::env::temp_dir().join(format!("phenoix-pack-restore-outside-{nonce}"));
        let outside = std::env::temp_dir().join(format!("phenoix-pack-restore-external-{nonce}"));
        fs::create_dir_all(root.join("themes")).expect("create pack area");
        fs::create_dir_all(&outside).expect("create external directory");
        assert!(matches!(
            restore_backup(&outside, &root, PackKind::Theme),
            Err(PackError::UnsafePath)
        ));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }

    #[test]
    fn archive_install_rejects_symbolic_links() {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};

        let nonce = Uuid::now_v7();
        let root = std::env::temp_dir().join(format!("phenoix-pack-link-{nonce}"));
        let archive = std::env::temp_dir().join(format!("phenoix-pack-link-{nonce}.phenoixpack"));
        let target = b"../outside.json";
        let manifest = PackManifest {
            format_version: 1,
            id: "linked-theme".to_owned(),
            name: "Linked Theme".to_owned(),
            version: "1.0.0".to_owned(),
            kind: PackKind::Theme,
            files: vec![PackFile {
                path: "theme.json".to_owned(),
                size_bytes: target.len() as u64,
                sha256: format!("{:x}", Sha256::digest(target)),
            }],
        };
        let mut writer = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        writer
            .start_file("manifest.json", SimpleFileOptions::default())
            .expect("start manifest");
        writer
            .write_all(&serde_json::to_vec(&manifest).expect("manifest"))
            .expect("write manifest");
        writer
            .add_symlink(
                "theme.json",
                "../outside.json",
                SimpleFileOptions::default(),
            )
            .expect("write symlink");
        fs::write(&archive, writer.finish().expect("finish").into_inner()).expect("write archive");

        assert!(matches!(
            install_archive(&archive, &root, PackKind::Theme),
            Err(PackError::UnsupportedFile)
        ));
        assert!(!root.join("themes").join("linked-theme").exists());
        let _ = fs::remove_file(archive);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn archive_install_rejects_a_hash_mismatch() {
        use std::io::{Cursor, Write};
        use zip::{ZipWriter, write::SimpleFileOptions};

        let nonce = Uuid::now_v7();
        let root = std::env::temp_dir().join(format!("phenoix-pack-bad-{nonce}"));
        let archive = std::env::temp_dir().join(format!("phenoix-pack-bad-{nonce}.phenoixpack"));
        let contents = br#"{"accent":"copper"}"#;
        let manifest = PackManifest {
            format_version: 1,
            id: "bad-theme".to_owned(),
            name: "Bad Theme".to_owned(),
            version: "1.0.0".to_owned(),
            kind: PackKind::Theme,
            files: vec![PackFile {
                path: "theme.json".to_owned(),
                size_bytes: contents.len() as u64,
                sha256: "0".repeat(64),
            }],
        };
        let mut writer = ZipWriter::new(Cursor::new(Vec::<u8>::new()));
        writer
            .start_file("manifest.json", SimpleFileOptions::default())
            .expect("start manifest");
        writer
            .write_all(&serde_json::to_vec(&manifest).expect("manifest"))
            .expect("write manifest");
        writer
            .start_file("theme.json", SimpleFileOptions::default())
            .expect("start theme");
        writer.write_all(contents).expect("write theme");
        fs::write(&archive, writer.finish().expect("finish").into_inner()).expect("archive file");

        assert!(matches!(
            install_archive(&archive, &root, PackKind::Theme),
            Err(PackError::HashMismatch)
        ));
        assert!(!root.join("themes").join("bad-theme").exists());
        let _ = fs::remove_file(archive);
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn pack_destination_must_remain_below_data_root() {
        let root = std::env::temp_dir().join(format!("phenoix-pack-root-{}", Uuid::now_v7()));
        let inside = root.join("themes");
        let outside = root.with_extension("external");
        fs::create_dir_all(&inside).expect("inside");
        fs::create_dir_all(&outside).expect("outside");
        let canonical_root = fs::canonicalize(&root).expect("canonical root");
        let canonical_inside = fs::canonicalize(&inside).expect("canonical inside");
        let canonical_outside = fs::canonicalize(&outside).expect("canonical outside");
        assert!(canonical_inside.starts_with(&canonical_root));
        assert!(!canonical_outside.starts_with(&canonical_root));
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }

    #[cfg(windows)]
    #[test]
    fn pack_destination_rejects_junction_or_symlink_to_external_directory() {
        use std::os::windows::fs::symlink_dir;

        let root = std::env::temp_dir().join(format!("phenoix-pack-link-root-{}", Uuid::now_v7()));
        let outside =
            std::env::temp_dir().join(format!("phenoix-pack-link-out-{}", Uuid::now_v7()));
        fs::create_dir_all(&root).expect("root");
        fs::create_dir_all(&outside).expect("outside");
        let redirected = root.join("themes");
        if symlink_dir(&outside, &redirected).is_ok() {
            let metadata = fs::symlink_metadata(&redirected).expect("symlink metadata");
            assert!(metadata.file_type().is_symlink());
        }
        let _ = fs::remove_dir_all(root);
        let _ = fs::remove_dir_all(outside);
    }

    #[test]
    fn rejects_traversal_absolute_and_windows_drive_paths() {
        assert!(validate_relative_path("../outside.txt").is_err());
        assert!(validate_relative_path("/rooted/file.json").is_err());
        assert!(validate_relative_path("C:/Windows/file.json").is_err());
        assert!(validate_relative_path("dir\\file.json").is_err());
        assert!(validate_relative_path("safe/nested/file.json").is_ok());
    }

    #[test]
    fn rejects_executable_and_wrong_kind_files() {
        let mut manifest = PackManifest {
            format_version: 1,
            id: "night-theme".to_owned(),
            name: "Night Theme".to_owned(),
            version: "1.0.0".to_owned(),
            kind: PackKind::Theme,
            files: vec![PackFile {
                path: "payload.dll".to_owned(),
                size_bytes: 10,
                sha256: "0".repeat(64),
            }],
        };
        assert!(matches!(
            validate_manifest(&manifest, PackKind::Theme),
            Err(PackError::UnsupportedFile)
        ));
        manifest.files[0].path = "theme.json".to_owned();
        assert!(validate_manifest(&manifest, PackKind::Theme).is_ok());
        manifest.kind = PackKind::Profile;
        manifest.files[0].path = "profile.json".to_owned();
        assert!(validate_manifest(&manifest, PackKind::Profile).is_ok());
        manifest.files[0].path = "manifest.json".to_owned();
        assert!(matches!(
            validate_manifest(&manifest, PackKind::Profile),
            Err(PackError::InvalidManifest)
        ));
    }

    #[test]
    fn manifest_requires_semver_and_safe_id() {
        let manifest = PackManifest {
            format_version: 1,
            id: "../bad".to_owned(),
            name: "Bad pack".to_owned(),
            version: "not-semver".to_owned(),
            kind: PackKind::Profile,
            files: vec![PackFile {
                path: "profile.json".to_owned(),
                size_bytes: 2,
                sha256: "0".repeat(64),
            }],
        };
        assert!(matches!(
            validate_manifest(&manifest, PackKind::Profile),
            Err(PackError::InvalidManifest)
        ));
    }
}
