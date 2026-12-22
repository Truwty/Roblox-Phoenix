#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Narrow Windows filesystem helpers for crash-safe same-volume replacement.

use std::{io, iter::once, os::windows::ffi::OsStrExt, path::Path};
use windows_sys::Win32::Storage::FileSystem::{
    MOVEFILE_REPLACE_EXISTING, MOVEFILE_WRITE_THROUGH, MoveFileExW,
};

fn path_to_wide(path: &Path) -> io::Result<Vec<u16>> {
    let wide: Vec<u16> = path.as_os_str().encode_wide().chain(once(0)).collect();
    if wide[..wide.len().saturating_sub(1)].contains(&0) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "path contains a NUL character",
        ));
    }
    Ok(wide)
}

/// Atomically moves a same-volume staged file over its destination.
///
/// The destination remains intact if replacement fails. The operating system performs
/// the replacement with write-through semantics so the directory update is flushed.
pub fn replace_file_atomically(source: &Path, destination: &Path) -> io::Result<()> {
    let source = path_to_wide(source)?;
    let destination = path_to_wide(destination)?;
    // SAFETY: both paths are NUL-terminated UTF-16 buffers kept alive for the call.
    // MoveFileExW consumes them synchronously and does not retain either pointer.
    let success = unsafe {
        MoveFileExW(
            source.as_ptr(),
            destination.as_ptr(),
            MOVEFILE_REPLACE_EXISTING | MOVEFILE_WRITE_THROUGH,
        )
    };
    if success == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn replacement_overwrites_existing_file_and_removes_staging_file() {
        let root = std::env::temp_dir().join(format!(
            "phenoix-replace-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&root).expect("create temp directory");
        let source = root.join("staged.tmp");
        let destination = root.join("record.dpapi");
        fs::write(&source, b"new encrypted record").expect("write source");
        fs::write(&destination, b"old encrypted record").expect("write destination");

        replace_file_atomically(&source, &destination).expect("replace existing file");
        assert_eq!(
            fs::read(&destination).expect("read destination"),
            b"new encrypted record"
        );
        assert!(!source.exists());

        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn replacement_creates_destination_when_missing() {
        let root = std::env::temp_dir().join(format!(
            "phenoix-replace-new-{}",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        fs::create_dir_all(&root).expect("create temp directory");
        let source = root.join("staged.tmp");
        let destination = root.join("record.dpapi");
        fs::write(&source, b"encrypted record").expect("write source");

        replace_file_atomically(&source, &destination).expect("replace missing file");
        assert_eq!(
            fs::read(&destination).expect("read destination"),
            b"encrypted record"
        );

        let _ = fs::remove_dir_all(root);
    }
}
