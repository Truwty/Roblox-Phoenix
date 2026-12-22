#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Narrow opt-in Windows-key suppression while the official Roblox Player owns the foreground.
//! The hook never records, stores, or forwards keyboard events to application code.

use std::{
    marker::PhantomData,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
};

use thiserror::Error;
use windows_sys::Win32::{
    Foundation::{GetLastError, HWND, LPARAM, LRESULT, WPARAM},
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::{
        CallNextHookEx, GetForegroundWindow, GetWindowThreadProcessId, KBDLLHOOKSTRUCT,
        SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
        WM_SYSKEYDOWN, WM_SYSKEYUP,
    },
};

static INPUT_GUARD_ACTIVE: AtomicBool = AtomicBool::new(false);

const VK_LWIN_CODE: u32 = 0x5B;
const VK_RWIN_CODE: u32 = 0x5C;

#[derive(Debug, Error)]
pub enum InputGuardError {
    #[error("Input Guard is already active")]
    AlreadyActive,
    #[error("Windows could not install the keyboard guard hook (Win32 {code})")]
    InstallFailed { code: u32 },
}

pub struct InputGuardSession {
    hook: windows_sys::Win32::UI::WindowsAndMessaging::HHOOK,
    _thread_bound: PhantomData<Rc<()>>,
}

impl InputGuardSession {
    /// Installs a low-level hook that suppresses only LWIN/RWIN for the official Roblox Player.
    ///
    /// The callback reads the virtual-key code only to compare it against the two Windows keys.
    /// All other input events are immediately passed to the next hook without being retained.
    pub fn install() -> Result<Self, InputGuardError> {
        INPUT_GUARD_ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .map_err(|_| InputGuardError::AlreadyActive)?;

        // SAFETY: a null module name returns this executable's loaded module handle.
        let module = unsafe { GetModuleHandleW(std::ptr::null()) };
        if module.is_null() {
            INPUT_GUARD_ACTIVE.store(false, Ordering::Release);
            return Err(InputGuardError::InstallFailed {
                // SAFETY: GetLastError reads the calling thread's last Win32 error.
                code: unsafe { GetLastError() },
            });
        }

        // SAFETY: hook_proc has the required system ABI and static lifetime. WH_KEYBOARD_LL
        // dispatches the callback to the installing thread, whose egui message loop is active.
        let hook = unsafe { SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), module, 0) };
        if hook.is_null() {
            INPUT_GUARD_ACTIVE.store(false, Ordering::Release);
            return Err(InputGuardError::InstallFailed {
                // SAFETY: GetLastError immediately follows the failed SetWindowsHookExW call.
                code: unsafe { GetLastError() },
            });
        }

        Ok(Self {
            hook,
            _thread_bound: PhantomData,
        })
    }

    pub fn is_active(&self) -> bool {
        INPUT_GUARD_ACTIVE.load(Ordering::Acquire)
    }
}

impl Drop for InputGuardSession {
    fn drop(&mut self) {
        INPUT_GUARD_ACTIVE.store(false, Ordering::Release);
        // SAFETY: self.hook is the owned HHOOK returned by SetWindowsHookExW.
        unsafe { UnhookWindowsHookEx(self.hook) };
    }
}

unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == 0 && INPUT_GUARD_ACTIVE.load(Ordering::Acquire) {
        let is_keyboard_transition = matches!(
            wparam as u32,
            WM_KEYDOWN | WM_KEYUP | WM_SYSKEYDOWN | WM_SYSKEYUP
        );
        if is_keyboard_transition && lparam != 0 {
            // SAFETY: for WH_KEYBOARD_LL, lParam points to a KBDLLHOOKSTRUCT while code >= 0.
            let event = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
            if is_windows_key(event.vkCode) && official_roblox_has_foreground() {
                // Returning non-zero suppresses only the Windows-key transition for Roblox.
                return 1;
            }
        }
    }

    // SAFETY: forward all non-matching events and negative hook codes to the existing hook chain.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

fn is_windows_key(vk_code: u32) -> bool {
    matches!(vk_code, VK_LWIN_CODE | VK_RWIN_CODE)
}

fn official_roblox_has_foreground() -> bool {
    // SAFETY: GetForegroundWindow returns the current foreground HWND or null.
    let hwnd: HWND = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return false;
    }
    let mut process_id = 0u32;
    // SAFETY: hwnd was obtained from GetForegroundWindow; process_id is a valid output pointer.
    unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    process_id != 0 && super::process::is_official_player_process_id(process_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_left_and_right_windows_keys_are_candidates_for_suppression() {
        assert!(is_windows_key(VK_LWIN_CODE));
        assert!(is_windows_key(VK_RWIN_CODE));
        assert!(!is_windows_key(0x09)); // Tab
        assert!(!is_windows_key(0x1B)); // Escape
        assert!(!is_windows_key(0x41)); // A
        assert!(!is_windows_key(0x5D)); // Applications key
    }
}
