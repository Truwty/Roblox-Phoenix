#![allow(unsafe_code)]
#![deny(unsafe_op_in_unsafe_fn)]

//! Per-user single-instance broker, notification-area icon and bounded named-pipe transport.
//! The pipe uses an explicit protected DACL for its owner and SYSTEM, and rejects remote clients.

use std::{
    io,
    mem::size_of,
    process::{Child, Command},
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex, OnceLock,
        atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use phenoix_ipc::{
    BrokerCommand, BrokerRequest, BrokerResponse, MAX_FRAME_BYTES, PROTOCOL_VERSION, decode_frame,
    encode_frame,
};
use thiserror::Error;
use uuid::Uuid;
use windows_sys::Win32::{
    Foundation::{
        CloseHandle, GENERIC_READ, GENERIC_WRITE, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE,
        LPARAM, LocalFree, POINT,
    },
    Security::Authorization::{
        ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
    },
    Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES},
    Storage::FileSystem::{
        CreateFileW, FILE_ATTRIBUTE_NORMAL, FlushFileBuffers, OPEN_EXISTING, PIPE_ACCESS_DUPLEX,
        ReadFile, WriteFile,
    },
    System::{
        Diagnostics::ToolHelp::{
            CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW,
            TH32CS_SNAPPROCESS,
        },
        LibraryLoader::GetModuleHandleW,
        Pipes::{
            ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, GetNamedPipeClientProcessId,
            PIPE_NOWAIT, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE,
        },
        Threading::{CreateMutexW, GetCurrentProcessId, WaitForSingleObject},
    },
    UI::{
        Shell::{
            NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW,
        },
        WindowsAndMessaging::{
            AppendMenuW, CreatePopupMenu, CreateWindowExW, DefWindowProcW, DestroyMenu,
            DestroyWindow, DispatchMessageW, EnumWindows, GetCursorPos, GetMessageW,
            GetWindowTextW, GetWindowThreadProcessId, IDI_APPLICATION, IsWindowVisible, LoadIconW,
            MB_ICONERROR, MB_OK, MB_SETFOREGROUND, MF_STRING, MSG, MessageBoxW, PostMessageW,
            PostQuitMessage, RegisterClassW, SW_RESTORE, SetForegroundWindow, ShowWindow,
            TPM_RIGHTBUTTON, TrackPopupMenu, TranslateMessage, WM_APP, WM_CLOSE, WM_COMMAND,
            WM_DESTROY, WM_LBUTTONDBLCLK, WM_LBUTTONUP, WM_NULL, WM_RBUTTONUP, WNDCLASSW,
            WS_OVERLAPPED,
        },
    },
};

const PIPE_NAME: &str = r"\\.\pipe\RobloxPhenoix.Broker.v1";
const MUTEX_NAME: &str = r"Local\RobloxPhenoix.Broker.v1";
const WINDOW_CLASS: &str = "RobloxPhenoixBrokerWindow";
const WINDOW_TITLE: &str = "Roblox Phenoix Broker";
const TRAY_ICON_ID: u32 = 1;
const WM_TRAY_CALLBACK: u32 = WM_APP + 41;
const WM_OPEN_DASHBOARD: u32 = WM_APP + 42;
const COMMAND_OPEN: usize = 1001;
const COMMAND_EXIT: usize = 1002;
const ERROR_ALREADY_EXISTS_CODE: u32 = 183;
const ERROR_PIPE_CONNECTED_CODE: u32 = 535;
const ERROR_NO_DATA_CODE: u32 = 232;
const ERROR_PIPE_LISTENING_CODE: u32 = 536;
const PIPE_CLIENT_TIMEOUT: Duration = Duration::from_secs(5);
const UI_STARTUP_TIMEOUT: Duration = Duration::from_secs(15);
const UI_STARTUP_POLL_INTERVAL: Duration = Duration::from_millis(50);
const EXISTING_BROKER_EXIT_TIMEOUT_MS: u32 = 8_000;
const UI_WINDOW_TITLE: &str = "ROBLOX PHOINEX";
const MAX_WORKER_ERROR_CHARS: usize = 2048;
const PIPE_BUFFER_BYTES: u32 = 16 * 1024;
static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);
static BROKER_HWND: AtomicIsize = AtomicIsize::new(0);
static BROKER_STATE: OnceLock<Arc<BrokerState>> = OnceLock::new();

#[derive(Debug, Error)]
pub enum BrokerError {
    #[error("Windows broker operation {operation} failed (Win32 {code})")]
    Windows { operation: &'static str, code: u32 },
    #[error("broker pipe operation failed: {0}")]
    Io(#[from] io::Error),
    #[error("broker IPC protocol rejected the response")]
    InvalidResponse,
    #[error("UI worker was not launched by the active Phenoix broker")]
    UntrustedWorker,
    #[error("dashboard worker exited before creating its window ({status})")]
    UiWorkerExited { status: String },
    #[error("dashboard worker did not create its window within {timeout_seconds} seconds")]
    UiStartupTimeout { timeout_seconds: u64 },
    #[error("dashboard worker failed to initialise: {message}")]
    UiWorkerStartupFailed { message: String },
    #[error(
        "an older Phoinex background process did not release its single-instance lock within {timeout_seconds} seconds"
    )]
    ExistingBrokerDidNotExit { timeout_seconds: u64 },
}

#[derive(Default)]
struct BrokerState {
    worker: Mutex<Option<Child>>,
    worker_nonce: Mutex<Option<String>>,
    worker_startup_error: Mutex<Option<String>>,
    exiting: AtomicBool,
}

struct FindWindowContext {
    process_id: u32,
    window: isize,
    title: Vec<u16>,
}

fn mutex_wait_succeeded(result: u32) -> bool {
    // WAIT_OBJECT_0 means the mutex was released; WAIT_ABANDONED_0 means its
    // previous owner terminated. Both results transfer ownership to this thread.
    matches!(result, 0 | 0x80)
}

fn take_worker_nonce(expected: &mut Option<String>, provided: &str) -> bool {
    if expected.as_deref() == Some(provided) {
        expected.take();
        true
    } else {
        false
    }
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn last_error(operation: &'static str) -> BrokerError {
    // SAFETY: GetLastError reads the calling thread's last Win32 error.
    BrokerError::Windows {
        operation,
        code: unsafe { GetLastError() },
    }
}

/// Starts the broker. A second invocation focuses the active dashboard or safely
/// replaces a stale tray-only broker before continuing startup.
pub fn run_broker() -> Result<(), BrokerError> {
    let mutex_name = wide(MUTEX_NAME);
    let (mutex_security, mutex_descriptor) = create_pipe_security_attributes()?;
    // SAFETY: the name and protected owner/SYSTEM security descriptor remain valid for the call.
    let mutex = unsafe { CreateMutexW(&mutex_security, 1, mutex_name.as_ptr()) };
    // Capture the result before LocalFree can overwrite this thread's last-error value.
    let create_mutex_error = unsafe { GetLastError() };
    // The kernel copies the security descriptor as part of CreateMutexW.
    unsafe { LocalFree(mutex_descriptor as _) };
    if mutex.is_null() {
        return Err(BrokerError::Windows {
            operation: "CreateMutexW",
            code: create_mutex_error,
        });
    }

    if create_mutex_error == ERROR_ALREADY_EXISTS_CODE {
        // Preserve normal single-instance behaviour when a dashboard is already visible.
        if let Some(hwnd) = find_process_window(0) {
            focus_window(hwnd);
            // SAFETY: mutex is the handle returned by CreateMutexW; it is not owned by us.
            let _ = unsafe { CloseHandle(mutex) };
            return Ok(());
        }

        // Ask the resident broker to open/focus its dashboard. Older releases returned
        // immediately after spawning the UI worker, so allow the complete UI startup window.
        let focus_result = send_command(BrokerCommand::Focus);
        let dashboard_timeout = if focus_result.as_ref().is_ok_and(|response| response.ok) {
            UI_STARTUP_TIMEOUT
        } else {
            Duration::from_secs(1)
        };
        if let Some(hwnd) = wait_for_any_dashboard_window(dashboard_timeout) {
            focus_window(hwnd);
            // SAFETY: mutex is the handle returned by CreateMutexW; it is not owned by us.
            let _ = unsafe { CloseHandle(mutex) };
            return Ok(());
        }

        // A resident tray broker with no dashboard is stale. Ask it to shut down normally,
        // then wait on the mutex handle; this process only takes over after the old owner exits.
        let _ = send_command(BrokerCommand::Exit);
        let wait_result = unsafe { WaitForSingleObject(mutex, EXISTING_BROKER_EXIT_TIMEOUT_MS) };
        if !mutex_wait_succeeded(wait_result) {
            let error = BrokerError::ExistingBrokerDidNotExit {
                timeout_seconds: u64::from(EXISTING_BROKER_EXIT_TIMEOUT_MS / 1_000),
            };
            show_startup_error(null_mut(), &error);
            // SAFETY: mutex is the handle returned by CreateMutexW; it has not been acquired.
            let _ = unsafe { CloseHandle(mutex) };
            return Err(error);
        }
        // WAIT_OBJECT_0 / WAIT_ABANDONED_0 transferred mutex ownership to this process.
        // Continue below and become the replacement broker.
    }

    let state = Arc::new(BrokerState::default());
    let _ = BROKER_STATE.set(Arc::clone(&state));
    thread::Builder::new()
        .name("phenoix-broker-pipe".to_owned())
        .spawn({
            let state = Arc::clone(&state);
            move || pipe_server_loop(state)
        })?;

    let class_name = wide(WINDOW_CLASS);
    let title = wide(WINDOW_TITLE);
    // SAFETY: a null module name requests the current executable module handle.
    let instance = unsafe { GetModuleHandleW(null()) };
    if instance.is_null() {
        let _ = unsafe { CloseHandle(mutex) };
        return Err(last_error("GetModuleHandleW"));
    }

    let window_class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: class_name.as_ptr(),
        ..Default::default()
    };
    // SAFETY: window_class and class_name remain alive for registration and the full message loop.
    if unsafe { RegisterClassW(&window_class) } == 0 {
        let _ = unsafe { CloseHandle(mutex) };
        return Err(last_error("RegisterClassW"));
    }

    // SAFETY: this creates a hidden, zero-sized owner window for the shell icon and broker menu.
    let hwnd = unsafe {
        CreateWindowExW(
            0,
            class_name.as_ptr(),
            title.as_ptr(),
            WS_OVERLAPPED,
            0,
            0,
            0,
            0,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if hwnd.is_null() {
        let _ = unsafe { CloseHandle(mutex) };
        return Err(last_error("CreateWindowExW"));
    }
    BROKER_HWND.store(hwnd as isize, Ordering::Release);

    if let Err(error) = add_tray_icon(hwnd) {
        let _ = unsafe { DestroyWindow(hwnd) };
        let _ = unsafe { CloseHandle(mutex) };
        return Err(error);
    }

    // Launch the dashboard on the first start. The broker remains resident behind it
    // so tray actions, second-instance focus requests and the privileged IPC path keep working.
    if let Err(error) = state.open_ui() {
        let message = wide(&format!("Phoinex could not open its dashboard.\n\n{error}"));
        let title = wide("Phoinex startup error");
        // SAFETY: the message and title buffers remain alive for the duration of MessageBoxW.
        unsafe {
            MessageBoxW(
                hwnd,
                message.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
            );
            remove_tray_icon(hwnd);
            DestroyWindow(hwnd);
            CloseHandle(mutex);
        }
        return Err(error);
    }

    // SAFETY: MSG is a plain Win32 message structure whose all-zero initial state is valid.
    let mut message: MSG = unsafe { std::mem::zeroed() };
    loop {
        // SAFETY: message is a valid writable MSG. Null HWND receives all thread messages.
        let result = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if result == -1 {
            let error = last_error("GetMessageW");
            let _ = unsafe { DestroyWindow(hwnd) };
            let _ = unsafe { CloseHandle(mutex) };
            return Err(error);
        }
        if result == 0 {
            break;
        }
        // SAFETY: message is the value returned by GetMessageW.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }

    state.exiting.store(true, Ordering::Release);
    state.park_ui();
    BROKER_HWND.store(0, Ordering::Release);
    let _ = unsafe { CloseHandle(mutex) };
    Ok(())
}

/// Confirms a UI worker is the direct child of the active broker.
pub fn validate_ui_parent(expected_parent_pid: u32) -> Result<(), BrokerError> {
    if expected_parent_pid == 0 {
        return Err(BrokerError::UntrustedWorker);
    }

    // SAFETY: TH32CS_SNAPPROCESS requests a read-only process snapshot.
    let snapshot = unsafe { CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) };
    if snapshot == INVALID_HANDLE_VALUE {
        return Err(last_error("CreateToolhelp32Snapshot"));
    }

    let current_pid = unsafe { GetCurrentProcessId() };
    let mut entry = PROCESSENTRY32W {
        dwSize: size_of::<PROCESSENTRY32W>() as u32,
        ..Default::default()
    };
    let mut parent_pid = None;
    // SAFETY: entry is a valid writable PROCESSENTRY32W with dwSize initialised as required.
    let mut has_entry = unsafe { Process32FirstW(snapshot, &mut entry) } != 0;
    while has_entry {
        if entry.th32ProcessID == current_pid {
            parent_pid = Some(entry.th32ParentProcessID);
            break;
        }
        // SAFETY: snapshot remains open and entry remains a valid writable structure.
        has_entry = unsafe { Process32NextW(snapshot, &mut entry) } != 0;
    }
    // SAFETY: snapshot is the owned handle returned by CreateToolhelp32Snapshot.
    let _ = unsafe { CloseHandle(snapshot) };

    if parent_pid != Some(expected_parent_pid) {
        return Err(BrokerError::UntrustedWorker);
    }
    Ok(())
}

/// Performs the one-time worker attestation after the OS parent-PID check.
pub fn authenticate_ui_worker(nonce: &str) -> Result<(), BrokerError> {
    if nonce.is_empty() || nonce.len() > 64 {
        return Err(BrokerError::UntrustedWorker);
    }
    let response = send_command(BrokerCommand::WorkerHello {
        nonce: nonce.to_owned(),
    })?;
    if response.ok {
        Ok(())
    } else {
        Err(BrokerError::UntrustedWorker)
    }
}

/// Sends a bounded command to the current session's broker and validates its reply.
pub fn send_command(command: BrokerCommand) -> Result<BrokerResponse, BrokerError> {
    let request = BrokerRequest::new(NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed), command);
    let frame = encode_frame(&request).map_err(|_| BrokerError::InvalidResponse)?;
    let pipe_name = wide(PIPE_NAME);
    let mut handle = INVALID_HANDLE_VALUE;

    for attempt in 0..30 {
        // SAFETY: pipe_name is NUL-terminated. The server applies the protected owner/SYSTEM DACL
        // and rejects remote clients; this client only connects to the local pipe instance.
        handle = unsafe {
            CreateFileW(
                pipe_name.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                0,
                null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                null_mut(),
            )
        };
        if handle != INVALID_HANDLE_VALUE {
            break;
        }
        let code = unsafe { GetLastError() };
        if code != 2 && code != 231 && code != 121 {
            return Err(BrokerError::Windows {
                operation: "CreateFileW(named pipe)",
                code,
            });
        }
        if attempt == 29 {
            return Err(BrokerError::Windows {
                operation: "Connect to Phenoix broker pipe",
                code,
            });
        }
        thread::sleep(Duration::from_millis(50));
    }

    let result = (|| {
        write_all(handle, &frame)?;
        let mut length_bytes = [0u8; 4];
        read_exact(handle, &mut length_bytes)?;
        let length = u32::from_le_bytes(length_bytes) as usize;
        if length == 0 || length > MAX_FRAME_BYTES {
            return Err(BrokerError::InvalidResponse);
        }
        let mut response_frame = vec![0u8; length + 4];
        response_frame[..4].copy_from_slice(&length_bytes);
        read_exact(handle, &mut response_frame[4..])?;
        let response: BrokerResponse =
            decode_frame(&response_frame).map_err(|_| BrokerError::InvalidResponse)?;
        if response.version != PROTOCOL_VERSION || response.request_id != request.request_id {
            return Err(BrokerError::InvalidResponse);
        }
        Ok(response)
    })();

    // SAFETY: handle is the owned pipe handle returned by CreateFileW.
    let _ = unsafe { CloseHandle(handle) };
    result
}

/// Builds a protected DACL granting access only to the pipe owner and SYSTEM.
///
/// OWNER RIGHTS resolves to the owner of this pipe object. The protected DACL deliberately
/// avoids the broader default named-pipe ACL, which can otherwise grant local read access to
/// Everyone and anonymous users. PIPE_REJECT_REMOTE_CLIENTS is still applied separately.
fn create_pipe_security_attributes()
-> Result<(SECURITY_ATTRIBUTES, PSECURITY_DESCRIPTOR), BrokerError> {
    let sddl = wide("D:P(A;;GA;;;SY)(A;;GA;;;OW)");
    let mut descriptor: PSECURITY_DESCRIPTOR = null_mut();

    // SAFETY: sddl is a live NUL-terminated UTF-16 buffer and descriptor is a valid out-pointer.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl.as_ptr(),
            SDDL_REVISION_1,
            &mut descriptor,
            null_mut(),
        )
    } == 0
    {
        return Err(last_error(
            "ConvertStringSecurityDescriptorToSecurityDescriptorW",
        ));
    }
    if descriptor.is_null() {
        return Err(BrokerError::InvalidResponse);
    }

    let attributes = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: descriptor,
        bInheritHandle: 0,
    };
    Ok((attributes, descriptor))
}

fn pipe_server_loop(state: Arc<BrokerState>) {
    let name = wide(PIPE_NAME);
    while !state.exiting.load(Ordering::Acquire) {
        // Null SECURITY_ATTRIBUTES use the process token's default DACL; PIPE_REJECT_REMOTE_CLIENTS
        // makes this endpoint local-only. The message protocol itself is length-bounded JSON.
        let (security_attributes, security_descriptor) = match create_pipe_security_attributes() {
            Ok(value) => value,
            Err(_) => {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
        };
        let pipe = unsafe {
            CreateNamedPipeW(
                name.as_ptr(),
                PIPE_ACCESS_DUPLEX,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_NOWAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                PIPE_BUFFER_BYTES,
                PIPE_BUFFER_BYTES,
                0,
                &security_attributes,
            )
        };
        // ConvertStringSecurityDescriptorToSecurityDescriptorW allocates with LocalAlloc.
        // CreateNamedPipeW copies the security descriptor synchronously during creation.
        unsafe { LocalFree(security_descriptor as _) };
        if pipe == INVALID_HANDLE_VALUE {
            thread::sleep(Duration::from_millis(500));
            continue;
        }

        let connected = connect_pipe_with_timeout(pipe);
        if connected {
            if let Ok(request) = read_request_with_timeout(pipe) {
                let mut client_process_id = 0u32;
                let response =
                    if unsafe { GetNamedPipeClientProcessId(pipe, &mut client_process_id) } != 0 {
                        handle_request(&state, request, client_process_id)
                    } else {
                        BrokerResponse::failure(
                            request.request_id,
                            "Could not identify the local IPC client process.",
                        )
                    };
                if let Ok(frame) = encode_frame(&response) {
                    let _ = write_response_and_flush(pipe, &frame);
                }
            }
            // SAFETY: pipe is still the connected server handle.
            let _ = unsafe { DisconnectNamedPipe(pipe) };
        }
        // SAFETY: pipe is the owned server handle returned by CreateNamedPipeW.
        let _ = unsafe { CloseHandle(pipe) };
    }
}

fn connect_pipe_with_timeout(pipe: HANDLE) -> bool {
    let deadline = Instant::now() + PIPE_CLIENT_TIMEOUT;

    loop {
        // PIPE_NOWAIT ensures ConnectNamedPipe never blocks the broker indefinitely.
        // SAFETY: pipe is an owned server handle returned by CreateNamedPipeW.
        if unsafe { ConnectNamedPipe(pipe, null_mut()) } != 0 {
            return true;
        }

        // SAFETY: GetLastError immediately follows ConnectNamedPipe.
        let code = unsafe { GetLastError() };
        if code == ERROR_PIPE_CONNECTED_CODE {
            return true;
        }
        if code != ERROR_PIPE_LISTENING_CODE || Instant::now() >= deadline {
            return false;
        }
        thread::sleep(Duration::from_millis(5));
    }
}

fn read_request_with_timeout(pipe: HANDLE) -> Result<BrokerRequest, BrokerError> {
    let deadline = Instant::now() + PIPE_CLIENT_TIMEOUT;
    let mut length_bytes = [0u8; 4];
    read_exact_with_timeout(pipe, &mut length_bytes, deadline)?;

    let length = u32::from_le_bytes(length_bytes) as usize;
    if length == 0 || length > MAX_FRAME_BYTES {
        return Err(BrokerError::InvalidResponse);
    }

    let mut frame = vec![0u8; length + 4];
    frame[..4].copy_from_slice(&length_bytes);
    read_exact_with_timeout(pipe, &mut frame[4..], deadline)?;
    decode_frame(&frame).map_err(|_| BrokerError::InvalidResponse)
}

fn read_exact_with_timeout(
    handle: HANDLE,
    buffer: &mut [u8],
    deadline: Instant,
) -> Result<(), BrokerError> {
    let mut offset = 0usize;
    while offset < buffer.len() {
        let mut read = 0u32;
        // SAFETY: the remaining slice is writable and its length is passed to ReadFile.
        if unsafe {
            ReadFile(
                handle,
                buffer[offset..].as_mut_ptr(),
                (buffer.len() - offset).min(u32::MAX as usize) as u32,
                &mut read,
                null_mut(),
            )
        } == 0
        {
            // SAFETY: GetLastError immediately follows ReadFile.
            let code = unsafe { GetLastError() };
            if code == ERROR_NO_DATA_CODE && Instant::now() < deadline {
                thread::sleep(Duration::from_millis(5));
                continue;
            }
            return Err(BrokerError::Windows {
                operation: "ReadFile(named pipe request)",
                code,
            });
        }
        if read == 0 {
            return Err(BrokerError::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "named pipe closed before the request frame was complete",
            )));
        }
        offset += read as usize;
        if Instant::now() >= deadline && offset < buffer.len() {
            return Err(BrokerError::Io(io::Error::new(
                io::ErrorKind::TimedOut,
                "named pipe request exceeded its five-second deadline",
            )));
        }
    }
    Ok(())
}

fn write_all(handle: HANDLE, mut bytes: &[u8]) -> Result<(), BrokerError> {
    while !bytes.is_empty() {
        let mut written = 0u32;
        // SAFETY: the supplied slice remains valid and writable length is reported separately.
        if unsafe {
            WriteFile(
                handle,
                bytes.as_ptr(),
                bytes.len().min(u32::MAX as usize) as u32,
                &mut written,
                null_mut(),
            )
        } == 0
        {
            return Err(last_error("WriteFile"));
        }
        if written == 0 {
            return Err(BrokerError::Io(io::Error::new(
                io::ErrorKind::WriteZero,
                "named pipe returned a zero-length write",
            )));
        }
        bytes = &bytes[written as usize..];
    }
    Ok(())
}

/// Writes a broker reply and waits until the connected client has consumed it.
///
/// DisconnectNamedPipe discards unread bytes. Flushing here is therefore part of
/// the response protocol, not an optional durability step.
fn write_response_and_flush(handle: HANDLE, bytes: &[u8]) -> Result<(), BrokerError> {
    write_all(handle, bytes)?;
    // SAFETY: handle is the connected server end of the named pipe and was opened for duplex I/O.
    if unsafe { FlushFileBuffers(handle) } == 0 {
        return Err(last_error("FlushFileBuffers(named pipe response)"));
    }
    Ok(())
}

fn read_exact(handle: HANDLE, buffer: &mut [u8]) -> Result<(), BrokerError> {
    let mut offset = 0usize;
    while offset < buffer.len() {
        let mut read = 0u32;
        // SAFETY: the remaining slice is writable and its size is supplied to ReadFile.
        if unsafe {
            ReadFile(
                handle,
                buffer[offset..].as_mut_ptr(),
                (buffer.len() - offset).min(u32::MAX as usize) as u32,
                &mut read,
                null_mut(),
            )
        } == 0
        {
            return Err(last_error("ReadFile"));
        }
        if read == 0 {
            return Err(BrokerError::Io(io::Error::new(
                io::ErrorKind::UnexpectedEof,
                "named pipe closed before the frame was complete",
            )));
        }
        offset += read as usize;
    }
    Ok(())
}

fn request_dashboard_open() -> Result<(), BrokerError> {
    // The pipe listener starts shortly before the hidden broker window is created.
    // Wait briefly for that HWND rather than rejecting a second launch during this gap.
    let deadline = Instant::now() + Duration::from_secs(5);
    let hwnd = loop {
        let hwnd = BROKER_HWND.load(Ordering::Acquire) as HWND;
        if !hwnd.is_null() {
            break hwnd;
        }
        if Instant::now() >= deadline {
            return Err(BrokerError::Io(io::Error::new(
                io::ErrorKind::TimedOut,
                "The Phoinex broker window was not created in time for an Open request.",
            )));
        }
        thread::sleep(Duration::from_millis(10));
    };

    // The broker's UI thread owns eframe startup. Posting rather than opening the UI
    // directly on the pipe worker keeps the pipe free for the UI child's nonce handshake.
    if unsafe { PostMessageW(hwnd, WM_OPEN_DASHBOARD, 0, 0) } == 0 {
        return Err(last_error("PostMessageW(open dashboard)"));
    }
    Ok(())
}

fn handle_request(
    state: &BrokerState,
    request: BrokerRequest,
    client_process_id: u32,
) -> BrokerResponse {
    if request.version != PROTOCOL_VERSION {
        return BrokerResponse::failure(request.request_id, "Unsupported broker protocol version.");
    }

    let (ok, message) = match request.command {
        BrokerCommand::Focus => match request_dashboard_open() {
            Ok(()) => (true, "Dashboard open request queued.".to_owned()),
            Err(error) => (false, error.to_string()),
        },
        BrokerCommand::OpenPlace { place_id } if place_id > 0 => {
            match super::launcher::open_place(place_id) {
                Ok(()) => {
                    state.park_ui();
                    (
                        true,
                        format!("Opened Roblox place {place_id} using the official handler."),
                    )
                }
                Err(error) => (false, format!("Could not open Roblox place: {error}")),
            }
        }
        BrokerCommand::OpenPlace { .. } => {
            (false, "Place ID must be greater than zero.".to_owned())
        }
        BrokerCommand::WorkerHello { nonce } => {
            if state.accept_worker_nonce(&nonce, client_process_id) {
                (true, "Phenoix UI worker authenticated.".to_owned())
            } else {
                (false, "Phenoix UI worker authentication failed.".to_owned())
            }
        }
        BrokerCommand::WorkerFailed { message } => {
            if state.record_worker_failure(client_process_id, &message) {
                (true, "Dashboard startup failure recorded.".to_owned())
            } else {
                (
                    false,
                    "Dashboard failure report came from an unrecognised worker.".to_owned(),
                )
            }
        }
        BrokerCommand::Park => {
            state.park_ui();
            (true, "Phenoix UI parked.".to_owned())
        }
        BrokerCommand::Exit => {
            state.park_ui();
            let hwnd = BROKER_HWND.load(Ordering::Acquire) as HWND;
            if !hwnd.is_null() {
                // SAFETY: hwnd is the broker's own live hidden window while the message loop runs.
                unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
            }
            (true, "Phenoix broker is closing.".to_owned())
        }
    };

    if ok {
        BrokerResponse::success(request.request_id, message)
    } else {
        BrokerResponse::failure(request.request_id, message)
    }
}

impl BrokerState {
    fn open_ui(&self) -> Result<(), BrokerError> {
        let mut worker = self
            .worker
            .lock()
            .map_err(|_| BrokerError::Io(io::Error::other("UI worker state mutex is poisoned")))?;
        if let Some(child) = worker.as_mut() {
            if child.try_wait()?.is_none() {
                let process_id = child.id();
                drop(worker);
                return match wait_for_worker_window(self, process_id, UI_STARTUP_TIMEOUT) {
                    Ok(hwnd) => {
                        focus_window(hwnd);
                        Ok(())
                    }
                    Err(error) => {
                        self.stop_ui_worker(process_id);
                        Err(error)
                    }
                };
            }
        }
        *worker = None;

        let executable = std::env::current_exe().map_err(BrokerError::Io)?;
        let nonce = Uuid::now_v7().to_string();
        {
            let mut expected = self.worker_nonce.lock().map_err(|_| {
                BrokerError::Io(io::Error::other("UI worker nonce mutex is poisoned"))
            })?;
            *expected = Some(nonce.clone());
        }
        if let Ok(mut startup_error) = self.worker_startup_error.lock() {
            *startup_error = None;
        }

        let child = match Command::new(executable)
            .arg("--ui")
            .arg("--parent-pid")
            .arg(std::process::id().to_string())
            .env(phenoix_ipc::WORKER_NONCE_ENV, &nonce)
            .spawn()
        {
            Ok(child) => child,
            Err(error) => {
                if let Ok(mut expected) = self.worker_nonce.lock() {
                    *expected = None;
                }
                return Err(BrokerError::Io(error));
            }
        };

        let process_id = child.id();
        *worker = Some(child);
        drop(worker);

        match wait_for_worker_window(self, process_id, UI_STARTUP_TIMEOUT) {
            Ok(hwnd) => {
                focus_window(hwnd);
                Ok(())
            }
            Err(error) => {
                self.stop_ui_worker(process_id);
                Err(error)
            }
        }
    }

    fn record_worker_failure(&self, client_process_id: u32, message: &str) -> bool {
        if client_process_id == 0 {
            return false;
        }
        let Ok(mut worker) = self.worker.lock() else {
            return false;
        };
        let Some(child) = worker.as_mut() else {
            return false;
        };
        if child.id() != client_process_id || child.try_wait().ok().flatten().is_some() {
            return false;
        }
        drop(worker);

        let message = message
            .chars()
            .take(MAX_WORKER_ERROR_CHARS)
            .collect::<String>();
        let Ok(mut startup_error) = self.worker_startup_error.lock() else {
            return false;
        };
        *startup_error = Some(message);
        true
    }

    fn take_worker_failure(&self) -> Option<String> {
        self.worker_startup_error.lock().ok()?.take()
    }

    fn stop_ui_worker(&self, process_id: u32) {
        if let Ok(mut worker) = self.worker.lock() {
            if worker
                .as_ref()
                .is_some_and(|child| child.id() == process_id)
            {
                if let Some(mut child) = worker.take() {
                    let _ = child.kill();
                    let _ = child.wait();
                }
            }
        }
        if let Ok(mut expected) = self.worker_nonce.lock() {
            *expected = None;
        }
    }

    fn accept_worker_nonce(&self, nonce: &str, client_process_id: u32) -> bool {
        if nonce.is_empty() || nonce.len() > 64 || client_process_id == 0 {
            return false;
        }

        let Ok(mut worker) = self.worker.lock() else {
            return false;
        };
        let Some(child) = worker.as_mut() else {
            return false;
        };
        if child.id() != client_process_id || child.try_wait().ok().flatten().is_some() {
            return false;
        }
        drop(worker);

        let Ok(mut expected) = self.worker_nonce.lock() else {
            return false;
        };
        take_worker_nonce(&mut expected, nonce)
    }

    fn park_ui(&self) {
        if let Ok(mut worker) = self.worker.lock() {
            if let Some(child) = worker.as_mut() {
                if child.try_wait().ok().flatten().is_none() {
                    post_process_window_message(child.id(), WM_CLOSE);
                } else {
                    *worker = None;
                }
            }
        }
    }
}

fn wait_for_worker_window(
    state: &BrokerState,
    process_id: u32,
    timeout: Duration,
) -> Result<HWND, BrokerError> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(message) = state.take_worker_failure() {
            return Err(BrokerError::UiWorkerStartupFailed { message });
        }
        if let Some(hwnd) = find_process_window(process_id) {
            return Ok(hwnd);
        }

        let status = {
            let mut worker = state.worker.lock().map_err(|_| {
                BrokerError::Io(io::Error::other("UI worker state mutex is poisoned"))
            })?;
            let child = worker
                .as_mut()
                .filter(|child| child.id() == process_id)
                .ok_or_else(|| BrokerError::Io(io::Error::other("UI worker handle disappeared")))?;
            child.try_wait()?
        };
        if let Some(status) = status {
            return Err(BrokerError::UiWorkerExited {
                status: status.to_string(),
            });
        }
        if Instant::now() >= deadline {
            return Err(BrokerError::UiStartupTimeout {
                timeout_seconds: timeout.as_secs(),
            });
        }
        thread::sleep(UI_STARTUP_POLL_INTERVAL);
    }
}

fn focus_window(hwnd: HWND) {
    // SAFETY: the window was enumerated and matched to the expected Phoinex worker process.
    unsafe {
        ShowWindow(hwnd, SW_RESTORE);
        SetForegroundWindow(hwnd);
    }
}

fn post_process_window_message(process_id: u32, message: u32) {
    if let Some(hwnd) = find_process_window(process_id) {
        // SAFETY: the target HWND belongs to the current Phoinex UI worker.
        unsafe { PostMessageW(hwnd, message, 0, 0) };
    }
}

fn wait_for_any_dashboard_window(timeout: Duration) -> Option<HWND> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(hwnd) = find_process_window(0) {
            return Some(hwnd);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(UI_STARTUP_POLL_INTERVAL);
    }
}

fn find_process_window(process_id: u32) -> Option<HWND> {
    let mut context = FindWindowContext {
        process_id,
        window: 0,
        title: wide(UI_WINDOW_TITLE),
    };
    // SAFETY: context remains valid for the synchronous EnumWindows callback sequence.
    unsafe {
        EnumWindows(
            Some(find_phenoix_window),
            (&mut context as *mut FindWindowContext) as LPARAM,
        );
    }
    (context.window != 0).then_some(context.window as HWND)
}

unsafe extern "system" fn find_phenoix_window(hwnd: HWND, parameter: LPARAM) -> i32 {
    // SAFETY: EnumWindows passes the same context pointer supplied by the caller.
    let context = unsafe { &mut *(parameter as *mut FindWindowContext) };
    let mut process_id = 0u32;
    // SAFETY: hwnd is supplied by EnumWindows and process_id is writable.
    unsafe { GetWindowThreadProcessId(hwnd, &mut process_id) };
    if (context.process_id != 0 && process_id != context.process_id)
        || unsafe { IsWindowVisible(hwnd) } == 0
    {
        return 1;
    }

    let mut title = [0u16; 128];
    // SAFETY: title is a writable UTF-16 buffer and hwnd is supplied by EnumWindows.
    let length = unsafe { GetWindowTextW(hwnd, title.as_mut_ptr(), title.len() as i32) };
    if length > 0 && title[..length as usize] == context.title[..context.title.len() - 1] {
        context.window = hwnd as isize;
        0
    } else {
        1
    }
}

fn add_tray_icon(hwnd: HWND) -> Result<(), BrokerError> {
    let mut data: NOTIFYICONDATAW = unsafe {
        // SAFETY: NOTIFYICONDATAW is a plain Win32 data structure; zero is a valid
        // initial state for its optional fields before the required fields are populated.
        std::mem::zeroed()
    };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ICON_ID;
    data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
    data.uCallbackMessage = WM_TRAY_CALLBACK;
    // SAFETY: null HINSTANCE plus IDI_APPLICATION requests the system's standard application icon.
    data.hIcon = unsafe { LoadIconW(null_mut(), IDI_APPLICATION) };
    let tip = wide("Roblox Phenoix");
    for (slot, value) in data.szTip.iter_mut().zip(tip.iter().copied()) {
        *slot = value;
    }
    // SAFETY: data is fully initialised for the requested NIF fields and hwnd belongs to this process.
    if unsafe { Shell_NotifyIconW(NIM_ADD, &data) } == 0 {
        return Err(last_error("Shell_NotifyIconW(NIM_ADD)"));
    }
    Ok(())
}

fn remove_tray_icon(hwnd: HWND) {
    let mut data: NOTIFYICONDATAW = unsafe {
        // SAFETY: zero is a valid initial state; only hWnd and uID are required for NIM_DELETE.
        std::mem::zeroed()
    };
    data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    data.hWnd = hwnd;
    data.uID = TRAY_ICON_ID;
    // SAFETY: NIM_DELETE identifies the shell icon by its owner window and ID.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
}

fn show_startup_error(hwnd: HWND, error: &BrokerError) {
    let message = wide(&format!(
        "Phoinex could not start its dashboard.\n\n{error}"
    ));
    let title = wide("Phoinex startup error");
    // SAFETY: message and title remain alive for the duration of MessageBoxW.
    unsafe {
        MessageBoxW(
            hwnd,
            message.as_ptr(),
            title.as_ptr(),
            MB_OK | MB_ICONERROR | MB_SETFOREGROUND,
        );
    }
}

fn show_tray_menu(hwnd: HWND) {
    // SAFETY: CreatePopupMenu returns an owned menu handle or null.
    let menu = unsafe { CreatePopupMenu() };
    if menu.is_null() {
        return;
    }
    let open = wide("Open Phenoix");
    let exit = wide("Exit");
    // SAFETY: labels remain alive until the menu is destroyed.
    unsafe {
        AppendMenuW(menu, MF_STRING, COMMAND_OPEN, open.as_ptr());
        AppendMenuW(menu, MF_STRING, COMMAND_EXIT, exit.as_ptr());
    }
    let mut point = POINT { x: 0, y: 0 };
    // SAFETY: point is a writable POINT structure.
    unsafe {
        GetCursorPos(&mut point);
        SetForegroundWindow(hwnd);
        TrackPopupMenu(menu, TPM_RIGHTBUTTON, point.x, point.y, 0, hwnd, null());
        PostMessageW(hwnd, WM_NULL, 0, 0);
        DestroyMenu(menu);
    }
}

unsafe extern "system" fn window_proc(
    hwnd: HWND,
    message: u32,
    wparam: usize,
    lparam: LPARAM,
) -> isize {
    match message {
        WM_OPEN_DASHBOARD => {
            if let Some(state) = BROKER_STATE.get() {
                // The calling process waits for the visible dashboard window and can
                // recover the broker if startup fails; do not block the pipe thread here.
                let _ = state.open_ui();
            }
            0
        }
        WM_TRAY_CALLBACK => {
            match lparam as u32 {
                WM_LBUTTONUP | WM_LBUTTONDBLCLK => {
                    if let Some(state) = BROKER_STATE.get() {
                        if let Err(error) = state.open_ui() {
                            show_startup_error(hwnd, &error);
                        }
                    }
                }
                WM_RBUTTONUP => show_tray_menu(hwnd),
                _ => {}
            }
            0
        }
        WM_COMMAND => {
            match (wparam & 0xffff) as usize {
                COMMAND_OPEN => {
                    if let Some(state) = BROKER_STATE.get() {
                        if let Err(error) = state.open_ui() {
                            show_startup_error(hwnd, &error);
                        }
                    }
                }
                COMMAND_EXIT => {
                    // SAFETY: hwnd is the broker's owner window.
                    unsafe { DestroyWindow(hwnd) };
                }
                _ => {}
            }
            0
        }
        WM_CLOSE => {
            // SAFETY: hwnd is the broker's owner window.
            unsafe { DestroyWindow(hwnd) };
            0
        }
        WM_DESTROY => {
            remove_tray_icon(hwnd);
            // SAFETY: this is the broker's message-loop thread.
            unsafe { PostQuitMessage(0) };
            0
        }
        _ => {
            // SAFETY: unhandled messages are delegated to the normal Win32 procedure.
            unsafe { DefWindowProcW(hwnd, message, wparam, lparam) }
        }
    }
}

#[cfg(test)]
mod broker_security_tests {
    use super::take_worker_nonce;

    #[test]
    fn mutex_wait_accepts_signalled_and_abandoned_ownership_results_only() {
        assert!(super::mutex_wait_succeeded(0));
        assert!(super::mutex_wait_succeeded(0x80));
        assert!(!super::mutex_wait_succeeded(0x102));
        assert!(!super::mutex_wait_succeeded(u32::MAX));
    }

    #[test]
    fn worker_nonce_mismatch_does_not_consume_expected_value() {
        let mut expected = Some("one-time-secret".to_owned());

        assert!(!take_worker_nonce(&mut expected, "attacker-guess"));
        assert_eq!(expected.as_deref(), Some("one-time-secret"));

        assert!(take_worker_nonce(&mut expected, "one-time-secret"));
        assert!(expected.is_none());
    }

    #[test]
    fn worker_nonce_is_consumed_after_exact_match() {
        let mut expected = Some("valid-worker-nonce".to_owned());

        assert!(take_worker_nonce(&mut expected, "valid-worker-nonce"));
        assert!(!take_worker_nonce(&mut expected, "valid-worker-nonce"));
        assert!(expected.is_none());
    }

    #[test]
    fn response_is_read_before_the_server_disconnects() {
        let name = super::wide(&format!(
            r"\\.\pipe\RobloxPhenoix.Test.{}",
            uuid::Uuid::now_v7()
        ));
        let server = unsafe {
            super::CreateNamedPipeW(
                name.as_ptr(),
                super::PIPE_ACCESS_DUPLEX,
                super::PIPE_TYPE_BYTE
                    | super::PIPE_READMODE_BYTE
                    | windows_sys::Win32::System::Pipes::PIPE_WAIT
                    | super::PIPE_REJECT_REMOTE_CLIENTS,
                1,
                4096,
                4096,
                0,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(server, super::INVALID_HANDLE_VALUE);

        let client = unsafe {
            super::CreateFileW(
                name.as_ptr(),
                super::GENERIC_READ | super::GENERIC_WRITE,
                0,
                std::ptr::null(),
                super::OPEN_EXISTING,
                super::FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        assert_ne!(client, super::INVALID_HANDLE_VALUE);

        let connected = unsafe { super::ConnectNamedPipe(server, std::ptr::null_mut()) };
        if connected == 0 {
            assert_eq!(
                unsafe { super::GetLastError() },
                super::ERROR_PIPE_CONNECTED_CODE
            );
        }

        let client_handle = client as isize;
        let reader = std::thread::spawn(move || {
            let client = client_handle as super::HANDLE;
            std::thread::sleep(std::time::Duration::from_millis(30));
            let mut received = [0u8; 8];
            let result = super::read_exact(client, &mut received);
            unsafe { super::CloseHandle(client) };
            result.map(|()| received)
        });

        let expected = *b"PHOINEX!";
        super::write_response_and_flush(server, &expected).unwrap();
        unsafe {
            super::DisconnectNamedPipe(server);
            super::CloseHandle(server);
        }

        assert_eq!(reader.join().unwrap().unwrap(), expected);
    }
}
