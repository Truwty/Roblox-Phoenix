#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! The only crate allowed to contain unsafe code. All exported operations have safe wrappers.

#[cfg(windows)]
pub mod audio;
#[cfg(windows)]
pub mod broker;
#[cfg(windows)]
pub mod dpapi;
#[cfg(windows)]
pub mod filesystem;
#[cfg(windows)]
pub mod input_guard;
#[cfg(windows)]
pub mod launcher;
#[cfg(windows)]
pub mod presence;
#[cfg(windows)]
pub mod process;

#[cfg(windows)]
pub use windows_sys::Win32::Foundation::HANDLE;

/// Reports whether this build is running on Windows.
pub const fn is_windows() -> bool {
    cfg!(windows)
}
