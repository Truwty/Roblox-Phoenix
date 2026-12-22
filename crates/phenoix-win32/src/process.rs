#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Explicit, reversible priority changes for the official Roblox Player process.
//! This module never reads or writes process memory and never suspends or terminates a process.

use std::{mem::size_of, path::Path};
use thiserror::Error;
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE, LPARAM},
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::{
            BELOW_NORMAL_PRIORITY_CLASS, GetPriorityClass, GetProcessTimes, OpenProcess,
            PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, QueryFullProcessImageNameW,
            SetPriorityClass,
        },
    },
    UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowThreadProcessId, IsWindowVisible, SW_RESTORE,
        SetForegroundWindow, ShowWindow,
    },
};

const ROBLOX_PLAYER_EXE: &str = "RobloxPlayerBeta.exe";
const ERROR_NO_MORE_FILES_CODE: u32 = 18;
const PROCESS_IMAGE_BUFFER_UNITS: usize = 32_768;

#[derive(Debug, Error)]
pub enum PriorityError {
    #[error("Roblox Player is not running")]
    NoRunningClient,
    #[error("Roblox Player has no visible top-level window")]
    NoPlayerWindow,
    #[error("Windows did not allow Roblox Player to be focused")]
    FocusDenied,
    #[error("{operation} failed with Windows error {code}")]
    Windows { operation: &'static str, code: u32 },
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PriorityRestoreReport {
    pub restored: usize,
    /// Processes whose priority changed after Phoinex lowered them are left untouched.
    pub changed_elsewhere: usize,
}

#[must_use = "keep this session alive while the lower priority should remain active"]
pub struct PrioritySession {
    guards: Vec<ProcessPriorityGuard>,
    already_below_normal: usize,
}

impl PrioritySession {
    pub fn changed_processes(&self) -> usize {
        self.guards.len()
    }

    pub fn already_below_normal_processes(&self) -> usize {
        self.already_below_normal
    }

    /// Restores only processes that are still at the priority class Phoinex applied.
    /// Manual priority changes made after activation are never overwritten.
    pub fn restore(self) -> Result<PriorityRestoreReport, PriorityError> {
        let mut report = PriorityRestoreReport::default();
        let mut first_error = None;

        for guard in self.guards {
            match guard.restore() {
                Ok(true) => report.restored += 1,
                Ok(false) => report.changed_elsewhere += 1,
                Err(error) => {
                    if first_error.is_none() {
                        first_error = Some(error);
                    }
                }
            }
        }

        match first_error {
            Some(error) => Err(error),
            None => Ok(report),
        }
    }
}

struct ProcessPriorityGuard {
    handle: HANDLE,
    previous_class: u32,
    active: bool,
}

impl ProcessPriorityGuard {
    fn restore_if_unchanged(&mut self) -> Result<bool, PriorityError> {
        if !self.active {
            return Ok(false);
        }

        // SAFETY: handle is owned by this guard and remains open for the duration of the call.
        let current = unsafe { GetPriorityClass(self.handle) };
        if current == 0 {
            return Err(last_error("GetPriorityClass"));
        }

        if current != BELOW_NORMAL_PRIORITY_CLASS {
            self.active = false;
            return Ok(false);
        }

        // SAFETY: the handle was opened with PROCESS_SET_INFORMATION.
        if unsafe { SetPriorityClass(self.handle, self.previous_class) } == 0 {
            return Err(last_error("SetPriorityClass"));
        }

        self.active = false;
        Ok(true)
    }

    fn matches_official_player(&self) -> Result<bool, PriorityError> {
        let mut image_path = vec![0u16; PROCESS_IMAGE_BUFFER_UNITS];
        let mut length = image_path.len() as u32;

        // SAFETY: the buffer is writable, its size is supplied, and the handle has
        // PROCESS_QUERY_LIMITED_INFORMATION. Windows writes at most the supplied length.
        if unsafe {
            QueryFullProcessImageNameW(self.handle, 0, image_path.as_mut_ptr(), &mut length)
        } == 0
        {
            return Err(last_error("QueryFullProcessImageNameW"));
        }

        let length = (length as usize).min(image_path.len());
        let full_path = String::from_utf16_lossy(&image_path[..length]);
        let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").map(std::path::PathBuf::from)
        else {
            return Ok(false);
        };
        Ok(is_official_player_path(
            Path::new(&full_path),
            &local_app_data,
        ))
    }

    fn restore(mut self) -> Result<bool, PriorityError> {
        self.restore_if_unchanged()
    }
}

impl Drop for ProcessPriorityGuard {
    fn drop(&mut self) {
        if self.active {
            // Best-effort restoration on normal Phoinex shutdown. Forced process termination
            // cannot run Drop; Windows then closes the handle but does not restore the class.
            let _ = self.restore_if_unchanged();
        }

        if !self.handle.is_null() {
            // SAFETY: this guard uniquely owns the process handle returned by OpenProcess.
            let _ = unsafe { CloseHandle(self.handle) };
            self.handle = std::ptr::null_mut();
        }
    }
}

/// Finds exact RobloxPlayerBeta.exe processes and lowers only those to BELOW_NORMAL.
///
/// The process handle requests only QUERY_LIMITED_INFORMATION and SET_INFORMATION.
/// No VM_READ, VM_WRITE, CREATE_THREAD, SUSPEND_RESUME or TERMINATE access is requested.
pub fn lower_running_roblox_priority() -> Result<PrioritySession, PriorityError> {
    let process_ids = find_roblox_player_processes()?;
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SET_INFORMATION;
    let mut guards = Vec::with_capacity(process_ids.len());
    let mut already_below_normal = 0usize;

    for process_id in process_ids {
        // SAFETY: access is restricted to querying process metadata and changing priority.
        let handle = unsafe { OpenProcess(access, 0, process_id) };
        if handle.is_null() {
            return Err(last_error("OpenProcess"));
        }

        let mut guard = ProcessPriorityGuard {
            handle,
            previous_class: 0,
            active: false,
        };

        // Re-check the full executable path after opening the PID to avoid acting on a
        // different process if the original process exited and Windows reused its PID.
        if !guard.matches_official_player()? {
            continue;
        }

        // SAFETY: handle remains owned and grants PROCESS_QUERY_LIMITED_INFORMATION.
        let previous_class = unsafe { GetPriorityClass(handle) };
        if previous_class == 0 {
            return Err(last_error("GetPriorityClass"));
        }

        if previous_class == BELOW_NORMAL_PRIORITY_CLASS {
            already_below_normal += 1;
            continue;
        }

        // SAFETY: handle was opened with PROCESS_SET_INFORMATION. Only the documented
        // BELOW_NORMAL_PRIORITY_CLASS is applied; no thread, memory or game data is touched.
        if unsafe { SetPriorityClass(handle, BELOW_NORMAL_PRIORITY_CLASS) } == 0 {
            return Err(last_error("SetPriorityClass"));
        }

        guard.previous_class = previous_class;
        guard.active = true;
        guards.push(guard);
    }

    if guards.is_empty() && already_below_normal == 0 {
        return Err(PriorityError::NoRunningClient);
    }

    Ok(PrioritySession {
        guards,
        already_below_normal,
    })
}

fn find_roblox_player_processes() -> Result<Vec<u32>, PriorityError> {
    // SAFETY: TH32CS_SNAPPROCESS requests a read-only process snapshot.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(last_error("CreateToolhelp32Snapshot"));
    }

    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut process_ids = Vec::new();

    // SAFETY: entry is a valid writable PROCESSENTRY32W with dwSize initialised as required.
    let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    let mut enumeration_error = None;

    if !has_entry {
        // SAFETY: GetLastError immediately follows the failed Tool Help call.
        let code = unsafe { GetLastError() };
        if code != ERROR_NO_MORE_FILES_CODE {
            enumeration_error = Some(code);
        }
    }

    while has_entry {
        let executable_end = entry
            .szExeFile
            .iter()
            .position(|unit| *unit == 0)
            .unwrap_or(entry.szExeFile.len());
        let executable = String::from_utf16_lossy(&entry.szExeFile[..executable_end]);

        if executable.eq_ignore_ascii_case(ROBLOX_PLAYER_EXE) && entry.th32ProcessID != 0 {
            process_ids.push(entry.th32ProcessID);
        }

        // SAFETY: snapshot remains open and entry remains a valid writable structure.
        has_entry = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
        if !has_entry {
            // SAFETY: GetLastError immediately follows the failed Tool Help call.
            let code = unsafe { GetLastError() };
            if code != ERROR_NO_MORE_FILES_CODE {
                enumeration_error = Some(code);
            }
        }
    }

    // SAFETY: snapshot is the owned handle returned by CreateToolhelp32Snapshot.
    let _ = unsafe { CloseHandle(snapshot) };

    if let Some(code) = enumeration_error {
        return Err(PriorityError::Windows {
            operation: "Process32FirstW/Process32NextW",
            code,
        });
    }

    if process_ids.is_empty() {
        Err(PriorityError::NoRunningClient)
    } else {
        Ok(process_ids)
    }
}

pub(crate) fn is_official_player_process_id(process_id: u32) -> bool {
    let access = PROCESS_QUERY_LIMITED_INFORMATION;
    // SAFETY: only limited process-query rights are requested. No memory or thread rights.
    let handle = unsafe { OpenProcess(access, 0, process_id) };
    if handle.is_null() {
        return false;
    }
    let guard = ProcessPriorityGuard {
        handle,
        previous_class: 0,
        active: false,
    };
    guard.matches_official_player().unwrap_or(false)
}

fn is_official_player_path(path: &Path, local_app_data: &Path) -> bool {
    let Some(executable) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !executable.eq_ignore_ascii_case(ROBLOX_PLAYER_EXE) {
        return false;
    }

    // The official Windows client installs into a version directory directly beneath
    // %LOCALAPPDATA%\Roblox\Versions. Reject same-named executables elsewhere.
    let versions_root = local_app_data.join("Roblox").join("Versions");
    let Ok(versions_root) = std::fs::canonicalize(versions_root) else {
        return false;
    };
    let Some(parent) = path.parent() else {
        return false;
    };
    let Ok(version_directory) = std::fs::canonicalize(parent) else {
        return false;
    };
    if version_directory.parent() != Some(versions_root.as_path()) {
        return false;
    }

    version_directory
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.to_ascii_lowercase().starts_with("version-"))
}

fn last_error(operation: &'static str) -> PriorityError {
    // SAFETY: GetLastError reads the calling thread's last Win32 error.
    let code = unsafe { GetLastError() };
    PriorityError::Windows { operation, code }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_player_in_the_current_users_official_versions_directory_is_accepted() {
        use std::fs;

        let root = std::env::temp_dir().join(format!(
            "phenoix-priority-path-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let version = root.join("Roblox").join("Versions").join("version-test");
        let elsewhere = root.join("Downloads");
        fs::create_dir_all(&version).expect("create Roblox version directory");
        fs::create_dir_all(&elsewhere).expect("create unrelated directory");

        let official = version.join(ROBLOX_PLAYER_EXE);
        let renamed_copy = elsewhere.join(ROBLOX_PLAYER_EXE);
        let wrong_executable = version.join("RobloxPlayerLauncher.exe");
        fs::write(&official, b"test").expect("create synthetic player path");
        fs::write(&renamed_copy, b"test").expect("create renamed copy path");
        fs::write(&wrong_executable, b"test").expect("create wrong executable path");

        assert!(is_official_player_path(&official, &root));
        assert!(!is_official_player_path(&renamed_copy, &root));
        assert!(!is_official_player_path(&wrong_executable, &root));
        assert!(!is_official_player_path(
            &root.join("Roblox").join("Versions").join(ROBLOX_PLAYER_EXE),
            &root
        ));

        let _ = fs::remove_dir_all(root);
    }
}

/// Verified, read-only process telemetry for the official Roblox Player.
#[derive(Debug, Clone, Copy)]
pub struct ProcessMetrics {
    pub process_id: u32,
    pub working_set_bytes: u64,
    pub private_bytes: u64,
    /// Cumulative user + kernel CPU time in 100-nanosecond units.
    pub cpu_time_100ns: u64,
    pub uptime_seconds: u64,
    pub is_foreground: bool,
}

fn filetime_value(value: FILETIME) -> u64 {
    ((value.dwHighDateTime as u64) << 32) | value.dwLowDateTime as u64
}

fn uptime_seconds_from_creation(creation: FILETIME) -> u64 {
    const WINDOWS_EPOCH_OFFSET_100NS: u64 = 116_444_736_000_000_000;
    let unix_100ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos()
        .min(u128::from(u64::MAX)) as u64
        / 100;
    let now = unix_100ns.saturating_add(WINDOWS_EPOCH_OFFSET_100NS);
    now.saturating_sub(filetime_value(creation)) / 10_000_000
}

/// Samples working set, private bytes and cumulative CPU time without VM access.
pub fn read_running_roblox_metrics() -> Result<Vec<ProcessMetrics>, PriorityError> {
    let process_ids = find_roblox_player_processes()?;
    let mut foreground_process_id = 0u32;
    let foreground_window = unsafe { GetForegroundWindow() };
    if !foreground_window.is_null() {
        // SAFETY: the foreground window is returned by the operating system.
        unsafe { GetWindowThreadProcessId(foreground_window, &mut foreground_process_id) };
    }

    let mut metrics = Vec::with_capacity(process_ids.len());
    for process_id in process_ids {
        // SAFETY: only PROCESS_QUERY_LIMITED_INFORMATION is requested. The handle is
        // never used to read memory, write memory, suspend threads or terminate the process.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
        if handle.is_null() {
            continue;
        }
        let guard = ProcessPriorityGuard {
            handle,
            previous_class: 0,
            active: false,
        };
        if !guard.matches_official_player()? {
            continue;
        }

        let mut creation = unsafe { std::mem::zeroed::<FILETIME>() };
        let mut _exit = unsafe { std::mem::zeroed::<FILETIME>() };
        let mut kernel = unsafe { std::mem::zeroed::<FILETIME>() };
        let mut user = unsafe { std::mem::zeroed::<FILETIME>() };
        // SAFETY: guard owns a limited-query process handle and all output pointers are valid.
        if unsafe { GetProcessTimes(handle, &mut creation, &mut _exit, &mut kernel, &mut user) }
            == 0
        {
            return Err(last_error("GetProcessTimes"));
        }

        // SAFETY: zeroed is the correct initial state for this C output structure; cb is set
        // to the exact size required by GetProcessMemoryInfo.
        let mut memory = unsafe { std::mem::zeroed::<PROCESS_MEMORY_COUNTERS_EX>() };
        memory.cb = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        // SAFETY: the function accepts PROCESS_MEMORY_COUNTERS_EX and the process handle has
        // PROCESS_QUERY_LIMITED_INFORMATION. No PROCESS_VM_READ rights are requested.
        if unsafe {
            GetProcessMemoryInfo(
                handle,
                (&mut memory as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
                memory.cb,
            )
        } == 0
        {
            return Err(last_error("GetProcessMemoryInfo"));
        }

        let cpu_time_100ns = filetime_value(kernel).saturating_add(filetime_value(user));
        metrics.push(ProcessMetrics {
            process_id,
            working_set_bytes: memory.WorkingSetSize as u64,
            private_bytes: memory.PrivateUsage as u64,
            cpu_time_100ns,
            uptime_seconds: uptime_seconds_from_creation(creation),
            is_foreground: foreground_process_id == process_id,
        });
    }

    if metrics.is_empty() {
        Err(PriorityError::NoRunningClient)
    } else {
        Ok(metrics)
    }
}

struct WindowSearch {
    process_id: u32,
    window: Option<HWND>,
}

unsafe extern "system" fn find_player_window(window: HWND, parameter: LPARAM) -> i32 {
    // SAFETY: EnumWindows passes the exact LPARAM supplied by focus_running_roblox.
    let search = unsafe { &mut *(parameter as *mut WindowSearch) };
    let mut process_id = 0u32;
    // SAFETY: window is a top-level HWND provided by EnumWindows and process_id is writable.
    unsafe { GetWindowThreadProcessId(window, &mut process_id) };
    // SAFETY: these APIs accept the currently enumerated top-level window.
    if process_id == search.process_id && unsafe { IsWindowVisible(window) } != 0 {
        search.window = Some(window);
        return 0;
    }
    1
}

/// Requests foreground focus for a visible window owned by the verified official client.
pub fn focus_running_roblox() -> Result<(), PriorityError> {
    let process_ids = find_roblox_player_processes()?;
    for process_id in process_ids {
        // SAFETY: the handle is limited to querying process information.
        let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, process_id) };
        if handle.is_null() {
            continue;
        }
        let guard = ProcessPriorityGuard {
            handle,
            previous_class: 0,
            active: false,
        };
        if !guard.matches_official_player()? {
            continue;
        }

        let mut search = WindowSearch {
            process_id,
            window: None,
        };
        // SAFETY: callback and LPARAM remain valid for this synchronous enumeration.
        let _ = unsafe {
            EnumWindows(
                Some(find_player_window),
                (&mut search as *mut WindowSearch) as LPARAM,
            )
        };
        if let Some(window) = search.window {
            // SAFETY: the HWND was returned by EnumWindows. Restoring and foregrounding it
            // does not send input to the game or alter its state.
            unsafe { ShowWindow(window, SW_RESTORE) };
            if unsafe { SetForegroundWindow(window) } != 0 {
                return Ok(());
            }
            return Err(PriorityError::FocusDenied);
        }
    }
    Err(PriorityError::NoPlayerWindow)
}
