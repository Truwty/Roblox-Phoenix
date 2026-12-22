#![forbid(unsafe_code)]

use std::io::{Cursor, Write};
use thiserror::Error;
use zip::write::SimpleFileOptions;

/// One explicitly selected log or text diagnostic. The caller supplies only text, never raw dumps.
pub struct ExportText<'a> {
    pub contents: &'a str,
}

/// Errors from building an opt-in redacted diagnostics archive.
#[derive(Debug, Error)]
pub enum ExportError {
    #[error("diagnostic archive could not be created")]
    Zip(#[from] zip::result::ZipError),
    #[error("diagnostic archive write failed")]
    Io(#[from] std::io::Error),
}

/// Creates a ZIP with generic entry names and redacts exact secrets plus credential-shaped patterns.
/// Source labels and filesystem paths are deliberately not copied into the archive.
pub fn build_redacted_zip(
    files: &[ExportText<'_>],
    known_secrets: &[&str],
) -> Result<Vec<u8>, ExportError> {
    let cursor = Cursor::new(Vec::new());
    let mut archive = zip::ZipWriter::new(cursor);
    let options = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);

    for (index, file) in files.iter().enumerate() {
        let name = format!("diagnostic_{index:03}.txt");
        let redacted =
            crate::redact_patterns(&crate::redact_known_secrets(file.contents, known_secrets));
        archive.start_file(name, options)?;
        archive.write_all(redacted.as_bytes())?;
    }

    let finished = archive.finish()?;
    Ok(finished.into_inner())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;
    use zip::ZipArchive;

    #[test]
    fn synthetic_secrets_are_absent_from_exported_zip() {
        let cookie = "SYNTHETIC_ROBLOSECURITY_COOKIE_01";
        let user_path = "C:\\Users\\SyntheticUser\\AppData\\Local\\RobloxPhenoix";
        let hwid = "SYNTHETIC-HWID-001122334455";
        let token = "SYNTHETIC-BEARER-TOKEN-01";
        let body = format!(
            "cookie={cookie}\npath={user_path}\nhwid={hwid}\nAuthorization: Bearer {token}\n"
        );
        let bytes = build_redacted_zip(
            &[ExportText { contents: &body }],
            &[cookie, user_path, hwid, token],
        )
        .expect("build export");

        for secret in [cookie, user_path, hwid, token] {
            assert!(!String::from_utf8_lossy(&bytes).contains(secret));
        }

        let mut archive = ZipArchive::new(Cursor::new(bytes)).expect("open archive");
        assert_eq!(archive.len(), 1);
        let mut entry = String::new();
        archive
            .by_index(0)
            .expect("entry")
            .read_to_string(&mut entry)
            .expect("read entry");
        for secret in [cookie, user_path, hwid, token] {
            assert!(!entry.contains(secret));
        }
        assert!(entry.contains("[REDACTED]"));
    }
}
