#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, TextEdit};
use phenoix_accounts::{AccountStore, ConfigProfileStore, ConfigScope, LaunchProfileStore};
use phenoix_core::AccountProfile;
use phenoix_diag::export::{ExportText, build_redacted_zip};
#[cfg(windows)]
use phenoix_ipc::BrokerCommand;
use phenoix_launch::recover_incomplete_transactions;
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver, TryRecvError},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tracing_subscriber::EnvFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum Section {
    #[default]
    Home,
    Accounts,
    Modules,
    Profiles,
    Configuration,
    Screenshots,
    Diagnostics,
    Settings,
}

impl Section {
    const ALL: [(Self, &'static str); 8] = [
        (Self::Home, "Home"),
        (Self::Accounts, "Accounts"),
        (Self::Modules, "Modules"),
        (Self::Profiles, "Experiences"),
        (Self::Configuration, "Config"),
        (Self::Screenshots, "Screenshots"),
        (Self::Diagnostics, "Diagnostics"),
        (Self::Settings, "Settings"),
    ];

    const fn title(self) -> &'static str {
        match self {
            Self::Home => "Overview",
            Self::Accounts => "Account profiles",
            Self::Modules => "Feature library",
            Self::Profiles => "Saved experiences",
            Self::Configuration => "Feature configuration",
            Self::Screenshots => "Screenshot Vault",
            Self::Diagnostics => "Diagnostics",
            Self::Settings => "Settings",
        }
    }
}

#[derive(Debug, Clone)]
struct ScreenshotEntry {
    path: PathBuf,
    name: String,
    size_bytes: u64,
    modified_unix: u64,
}

const MAX_SCREENSHOT_DEPTH: usize = 5;
const MAX_SCREENSHOT_DIRECTORIES: usize = 1_000;
const MAX_SCREENSHOT_ENTRIES: usize = 10_000;
const MAX_SCREENSHOT_FILES: usize = 500;

fn load_screenshot_preview(
    path: &Path,
    selected_directory: &Path,
) -> Result<(PathBuf, egui::ColorImage), String> {
    const MAX_PREVIEW_FILE_BYTES: u64 = 32 * 1024 * 1024;
    const MAX_PREVIEW_DIMENSION: u32 = 4096;
    const MAX_PREVIEW_ALLOCATION: u64 = 96 * 1024 * 1024;

    let selected_root = fs::canonicalize(selected_directory)
        .map_err(|_| "The selected screenshot folder is no longer available.".to_owned())?;
    let original_metadata = fs::symlink_metadata(path)
        .map_err(|_| "The screenshot file is no longer available.".to_owned())?;
    if original_metadata.file_type().is_symlink() || !original_metadata.is_file() {
        return Err(
            "The preview was blocked because the file is not a regular image file.".to_owned(),
        );
    }

    let canonical_path = fs::canonicalize(path)
        .map_err(|_| "The screenshot path could not be verified.".to_owned())?;
    if !canonical_path.starts_with(&selected_root) {
        return Err(
            "The preview was blocked because the image is outside the selected folder.".to_owned(),
        );
    }

    let metadata = fs::metadata(&canonical_path)
        .map_err(|_| "The screenshot file could not be inspected.".to_owned())?;
    if metadata.len() > MAX_PREVIEW_FILE_BYTES {
        return Err("This image is larger than the 32 MiB preview limit.".to_owned());
    }

    let mut reader = image::ImageReader::open(&canonical_path)
        .and_then(|reader| reader.with_guessed_format())
        .map_err(|error| format!("Could not read this image: {error}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PREVIEW_DIMENSION);
    limits.max_image_height = Some(MAX_PREVIEW_DIMENSION);
    limits.max_alloc = Some(MAX_PREVIEW_ALLOCATION);
    reader.limits(limits);

    let decoded = reader
        .decode()
        .map_err(|error| format!("Could not decode this image safely: {error}"))?;
    let thumbnail = decoded.thumbnail(720, 480).to_rgba8();
    let size = [thumbnail.width() as usize, thumbnail.height() as usize];
    let color_image = egui::ColorImage::from_rgba_unmultiplied(size, thumbnail.as_raw());

    Ok((canonical_path, color_image))
}

fn scan_screenshot_directory(
    selected_directory: &Path,
) -> Result<(Vec<ScreenshotEntry>, bool), String> {
    use std::collections::HashSet;

    let root = fs::canonicalize(selected_directory).map_err(|error| error.to_string())?;
    if !root.is_dir() {
        return Err("The selected screenshot location is not a directory.".to_owned());
    }

    let mut pending = vec![(root.clone(), 0usize)];
    let mut visited = HashSet::new();
    visited.insert(root.clone());

    let mut scanned_directories = 0usize;
    let mut scanned_entries = 0usize;
    let mut found = Vec::new();
    let mut truncated = false;

    while let Some((directory, depth)) = pending.pop() {
        if scanned_directories >= MAX_SCREENSHOT_DIRECTORIES {
            truncated = true;
            break;
        }
        scanned_directories += 1;

        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(_) => continue,
        };

        for entry_result in entries {
            if scanned_entries >= MAX_SCREENSHOT_ENTRIES || found.len() >= MAX_SCREENSHOT_FILES {
                truncated = true;
                break;
            }
            scanned_entries += 1;

            let Ok(entry) = entry_result else {
                continue;
            };
            let path = entry.path();
            let Ok(file_type) = entry.file_type() else {
                continue;
            };

            // Never follow symbolic links. Canonical containment below also prevents
            // directory junctions/reparse points from escaping the user-selected root.
            if file_type.is_symlink() {
                continue;
            }

            if file_type.is_dir() {
                if depth >= MAX_SCREENSHOT_DEPTH {
                    truncated = true;
                    continue;
                }
                let Ok(canonical_directory) = fs::canonicalize(&path) else {
                    continue;
                };
                if !canonical_directory.starts_with(&root)
                    || !visited.insert(canonical_directory.clone())
                {
                    continue;
                }
                pending.push((canonical_directory, depth + 1));
                continue;
            }

            if !file_type.is_file() {
                continue;
            }

            let extension = path
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            if !matches!(
                extension.as_str(),
                "png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif"
            ) {
                continue;
            }

            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                continue;
            }
            let Ok(canonical_file) = fs::canonicalize(&path) else {
                continue;
            };
            if !canonical_file.starts_with(&root) {
                continue;
            }
            let modified_unix = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or_default();

            found.push(ScreenshotEntry {
                name: entry.file_name().to_string_lossy().into_owned(),
                path: canonical_file,
                size_bytes: metadata.len(),
                modified_unix,
            });
        }

        if truncated {
            break;
        }
    }

    found.sort_by(|left, right| {
        right
            .modified_unix
            .cmp(&left.modified_unix)
            .then_with(|| left.path.cmp(&right.path))
    });

    Ok((found, truncated))
}

struct PhenoixApp {
    section: Section,
    data_dir: PathBuf,
    accounts: Option<AccountStore>,
    storage_error: Option<String>,
    username: String,
    display_name: String,
    user_id: String,
    place_id: String,
    screenshot_dir: String,
    status: String,
    status_is_error: bool,
    last_export: Option<PathBuf>,
    network_results: Option<Vec<phenoix_mods::network::EndpointProbe>>,
    network_receiver: Option<Receiver<Vec<phenoix_mods::network::EndpointProbe>>>,
    launch_profiles: Option<LaunchProfileStore>,
    launch_profile_error: Option<String>,
    launch_profile_name: String,
    launch_profile_place_id: String,
    screenshot_entries: Vec<ScreenshotEntry>,
    screenshot_scan_error: Option<String>,
    screenshot_preview: Option<(PathBuf, egui::TextureHandle)>,
    screenshot_preview_error: Option<String>,
    fflag_baseline_path: String,
    fflag_compare_path: String,
    fflag_diff: Option<phenoix_mods::fflag::SnapshotDiff>,
    fflag_error: Option<String>,
    effect_source_path: String,
    effect_preset: phenoix_mods::screenshot_effects::ScreenshotEffect,
    effect_output: Option<PathBuf>,
    effect_error: Option<String>,
    pack_archive_path: String,
    pack_kind: phenoix_mods::packs::PackKind,
    pack_import: Option<phenoix_mods::packs::InstalledPack>,
    pack_error: Option<String>,
    pack_backups: Vec<phenoix_mods::packs::PackBackup>,
    selected_pack_backup: Option<usize>,
    pack_backup_error: Option<String>,
    config_store: Option<ConfigProfileStore>,
    config_storage_error: Option<String>,
    config_feature_id: String,
    config_scope: ConfigScope,
    config_json: String,
    config_preview: Option<String>,
    config_error: Option<String>,
    #[cfg(windows)]
    priority_session: Option<phenoix_win32::process::PrioritySession>,
    #[cfg(windows)]
    audio_volume_percent: f32,
    #[cfg(windows)]
    audio_error: Option<String>,
    #[cfg(windows)]
    input_guard: Option<phenoix_win32::input_guard::InputGuardSession>,
    #[cfg(windows)]
    presence_app_id: String,
    #[cfg(windows)]
    presence_place_label: String,
    #[cfg(windows)]
    presence_show_place_name: bool,
    #[cfg(windows)]
    presence_show_place_id: bool,
    #[cfg(windows)]
    presence_show_username: bool,
    #[cfg(windows)]
    presence_privacy: String,
    #[cfg(windows)]
    presence_session: Option<phenoix_win32::presence::DiscordPresenceSession>,
    #[cfg(windows)]
    presence_error: Option<String>,
}

impl PhenoixApp {
    fn new() -> Self {
        let data_dir = data_directory();
        let (startup_status, startup_status_is_error) = match recover_incomplete_transactions(
            &data_dir,
        ) {
            Ok(report) if report.rolled_back > 0 || report.finalized > 0 => (
                format!(
                    "Startup recovery: {} interrupted install(s) rolled back; {} completed install(s) finalised.",
                    report.rolled_back, report.finalized
                ),
                false,
            ),
            Ok(_) => (
                "Ready. Roblox sign-in remains in the official client.".to_owned(),
                false,
            ),
            Err(error) => (format!("Pack recovery needs attention: {error}"), true),
        };
        let account_path = data_dir.join("accounts.json");
        let (accounts, storage_error) = match AccountStore::open(account_path) {
            Ok(store) => (Some(store), None),
            Err(error) => (None, Some(error.to_string())),
        };
        let (config_store, config_storage_error) =
            match ConfigProfileStore::open(data_dir.join("feature-configs.json")) {
                Ok(store) => (Some(store), None),
                Err(error) => (None, Some(error.to_string())),
            };
        let (launch_profiles, launch_profile_error) =
            match LaunchProfileStore::open(data_dir.join("launch-profiles.json")) {
                Ok(store) => (Some(store), None),
                Err(error) => (None, Some(error.to_string())),
            };
        let (pack_backups, pack_backup_error) = match phenoix_mods::packs::list_backups(&data_dir) {
            Ok(backups) => (backups, None),
            Err(error) => (Vec::new(), Some(error.to_string())),
        };
        let default_screenshot_dir = dirs_pictures().join("Roblox Phenoix");
        #[cfg(windows)]
        let presence_app_id = fs::read_to_string(data_dir.join("discord-application-id.txt"))
            .ok()
            .map(|value| value.trim().to_owned())
            .unwrap_or_default();
        let screenshot_dir = fs::read_to_string(data_dir.join("screenshot-directory.txt"))
            .ok()
            .map(|path| path.trim().to_owned())
            .filter(|path| !path.is_empty())
            .unwrap_or_else(|| default_screenshot_dir.to_string_lossy().into_owned());

        Self {
            section: Section::Home,
            data_dir,
            accounts,
            storage_error,
            username: String::new(),
            display_name: String::new(),
            user_id: String::new(),
            place_id: String::new(),
            screenshot_dir,
            status: startup_status,
            status_is_error: startup_status_is_error,
            last_export: None,
            network_results: None,
            network_receiver: None,
            launch_profiles,
            launch_profile_error,
            launch_profile_name: String::new(),
            launch_profile_place_id: String::new(),
            screenshot_entries: Vec::new(),
            screenshot_scan_error: None,
            screenshot_preview: None,
            screenshot_preview_error: None,
            fflag_baseline_path: String::new(),
            fflag_compare_path: String::new(),
            fflag_diff: None,
            fflag_error: None,
            effect_source_path: String::new(),
            effect_preset: phenoix_mods::screenshot_effects::ScreenshotEffect::Grayscale,
            effect_output: None,
            effect_error: None,
            pack_archive_path: String::new(),
            pack_kind: phenoix_mods::packs::PackKind::Theme,
            pack_import: None,
            pack_error: None,
            pack_backups,
            selected_pack_backup: None,
            pack_backup_error,
            config_store,
            config_storage_error,
            config_feature_id: "frame_pacer".to_owned(),
            config_scope: ConfigScope::Base,
            config_json: phenoix_mods::schemas::default_config("frame_pacer")
                .ok()
                .and_then(|value| serde_json::to_string_pretty(&value).ok())
                .unwrap_or_else(|| "{}".to_owned()),
            config_preview: None,
            config_error: None,
            #[cfg(windows)]
            priority_session: None,
            #[cfg(windows)]
            audio_volume_percent: 100.0,
            #[cfg(windows)]
            audio_error: None,
            #[cfg(windows)]
            input_guard: None,
            #[cfg(windows)]
            presence_app_id,
            #[cfg(windows)]
            presence_place_label: String::new(),
            #[cfg(windows)]
            presence_show_place_name: true,
            #[cfg(windows)]
            presence_show_place_id: false,
            #[cfg(windows)]
            presence_show_username: false,
            #[cfg(windows)]
            presence_privacy: "full".to_owned(),
            #[cfg(windows)]
            presence_session: None,
            #[cfg(windows)]
            presence_error: None,
        }
    }

    fn start_network_probe(&mut self, context: egui::Context) {
        if self.network_receiver.is_some() {
            return;
        }
        let (sender, receiver) = mpsc::channel();
        self.network_receiver = Some(receiver);
        self.network_results = None;
        self.set_status("Testing the fixed Roblox HTTPS endpoints…", false);

        let thread_result = std::thread::Builder::new()
            .name("phenoix-network-probe".to_owned())
            .spawn(move || {
                let results =
                    phenoix_mods::network::probe_known_roblox_endpoints(Duration::from_millis(900));
                let _ = sender.send(results);
                context.request_repaint();
            });
        if let Err(error) = thread_result {
            self.network_receiver = None;
            self.set_status(format!("Could not start network checks: {error}"), true);
        }
    }

    fn collect_network_probe(&mut self) {
        let result = self.network_receiver.as_ref().map(Receiver::try_recv);
        match result {
            Some(Ok(results)) => {
                self.network_receiver = None;
                self.network_results = Some(results);
                self.set_status("Roblox endpoint connectivity check finished.", false);
            }
            Some(Err(TryRecvError::Disconnected)) => {
                self.network_receiver = None;
                self.set_status("The network-check worker stopped unexpectedly.", true);
            }
            Some(Err(TryRecvError::Empty)) | None => {}
        }
    }

    fn set_status(&mut self, message: impl Into<String>, is_error: bool) {
        self.status = message.into();
        self.status_is_error = is_error;
    }

    fn profiles(&self) -> Vec<AccountProfile> {
        self.accounts
            .as_ref()
            .map(AccountStore::list)
            .unwrap_or_default()
    }

    fn active_profile(&self) -> Option<AccountProfile> {
        self.accounts.as_ref()?.active_profile().cloned()
    }

    fn add_account(&mut self) {
        let user_id = match self.user_id.trim().parse::<u64>() {
            Ok(value) if value > 0 => value,
            _ => {
                self.set_status("Enter a valid numeric Roblox user ID.", true);
                return;
            }
        };
        let Some(store) = self.accounts.as_mut() else {
            self.set_status(
                "Account storage is unavailable. Check the data-folder permissions.",
                true,
            );
            return;
        };
        match store.add_profile(&self.username, &self.display_name, user_id) {
            Ok(_) => {
                self.username.clear();
                self.display_name.clear();
                self.user_id.clear();
                self.set_status(
                    "Profile saved. Roblox credentials have not been accessed.",
                    false,
                );
            }
            Err(error) => self.set_status(error.to_string(), true),
        }
    }

    fn activate_account(&mut self, id: uuid::Uuid) {
        match self.accounts.as_mut().map(|store| store.set_active(id)) {
            Some(Ok(())) => self.set_status(
                "Local profile selected. Sign-in still happens in Roblox.",
                false,
            ),
            Some(Err(error)) => self.set_status(error.to_string(), true),
            None => self.set_status("Account storage is unavailable.", true),
        }
    }

    fn remove_account(&mut self, id: uuid::Uuid) {
        match self.accounts.as_mut().map(|store| store.remove(id)) {
            Some(Ok(_)) => self.set_status("Profile deleted from this device.", false),
            Some(Err(error)) => self.set_status(error.to_string(), true),
            None => self.set_status("Account storage is unavailable.", true),
        }
    }

    fn launch_client(&mut self) {
        #[cfg(windows)]
        match phenoix_win32::launcher::open_official_client() {
            Ok(()) => self.set_status("Opened the official Roblox client handler.", false),
            Err(error) => self.set_status(format!("Could not open Roblox: {error}"), true),
        }
        #[cfg(not(windows))]
        self.set_status(
            "The official Roblox launcher is supported on Windows builds.",
            true,
        );
    }

    fn launch_place(&mut self) {
        let id = match self.place_id.trim().parse::<u64>() {
            Ok(value) if value > 0 => value,
            _ => {
                self.set_status("Enter a valid public Roblox place ID.", true);
                return;
            }
        };
        #[cfg(windows)]
        match phenoix_win32::broker::send_command(BrokerCommand::OpenPlace { place_id: id }) {
            Ok(response) if response.ok => self.set_status(response.message, false),
            Ok(response) => self.set_status(response.message, true),
            Err(error) => self.set_status(
                format!("Could not contact the Phenoix broker: {error}"),
                true,
            ),
        }
        #[cfg(not(windows))]
        self.set_status("Experience launching is supported on Windows builds.", true);
    }

    fn open_audio_settings(&mut self) {
        #[cfg(windows)]
        match phenoix_win32::launcher::open_app_volume_settings() {
            Ok(()) => self.set_status("Opened Windows per-app volume settings.", false),
            Err(error) => self.set_status(format!("Could not open audio settings: {error}"), true),
        }
        #[cfg(not(windows))]
        self.set_status(
            "Per-app volume settings are available on Windows builds.",
            true,
        );
    }

    #[cfg(windows)]
    fn lower_roblox_priority(&mut self) {
        if self.priority_session.is_some() {
            self.set_status(
                "Restore the active priority session before starting another.",
                true,
            );
            return;
        }
        match phenoix_win32::process::lower_running_roblox_priority() {
            Ok(session) => {
                let changed = session.changed_processes();
                let already = session.already_below_normal_processes();
                self.priority_session = Some(session);
                if changed == 0 {
                    self.set_status(
                        format!("No change needed: {already} Roblox Player process(es) already use below-normal priority."),
                        false,
                    );
                } else {
                    self.set_status(
                        format!("Lowered {changed} Roblox Player process(es) to below-normal. Restore the original priority when finished."),
                        false,
                    );
                }
            }
            Err(error) => {
                self.set_status(format!("Could not lower Roblox priority: {error}"), true)
            }
        }
    }

    #[cfg(windows)]
    fn restore_roblox_priority(&mut self) {
        let Some(session) = self.priority_session.take() else {
            self.set_status("There is no active Roblox priority session.", false);
            return;
        };
        match session.restore() {
            Ok(report) => self.set_status(
                format!(
                    "Restored the original priority for {} process(es); left {} manually changed process(es) untouched.",
                    report.restored, report.changed_elsewhere
                ),
                false,
            ),
            Err(error) => self.set_status(
                format!("Some Roblox priority changes could not be restored: {error}"),
                true,
            ),
        }
    }

    #[cfg(windows)]
    fn read_roblox_audio_volume(&mut self) {
        match phenoix_win32::audio::read_roblox_volume_percent() {
            Ok(percent) => {
                self.audio_volume_percent = f32::from(percent);
                self.audio_error = None;
                self.set_status(format!("Read Roblox Player volume: {percent}%."), false);
            }
            Err(error) => {
                self.audio_error = Some(error.to_string());
                self.set_status(format!("Could not read Roblox volume: {error}"), true);
            }
        }
    }

    #[cfg(windows)]
    fn apply_roblox_audio_volume(&mut self) {
        let percent = self.audio_volume_percent.round().clamp(0.0, 100.0) as u8;
        match phenoix_win32::audio::set_roblox_volume_percent(percent) {
            Ok(sessions) => {
                self.audio_error = None;
                self.set_status(
                    format!("Set Roblox Player volume to {percent}% across {sessions} active audio session(s)."),
                    false,
                );
            }
            Err(error) => {
                self.audio_error = Some(error.to_string());
                self.set_status(format!("Could not set Roblox volume: {error}"), true);
            }
        }
    }

    fn open_roblox_home(&mut self) {
        #[cfg(windows)]
        match phenoix_win32::launcher::open_roblox_home() {
            Ok(()) => self.set_status("Opened the official Roblox website.", false),
            Err(error) => self.set_status(format!("Could not open Roblox: {error}"), true),
        }
        #[cfg(not(windows))]
        self.set_status("Open https://www.roblox.com/home in your browser.", false);
    }

    fn open_folder(&mut self, path: &Path) {
        if let Err(error) = fs::create_dir_all(path) {
            self.set_status(format!("Could not create folder: {error}"), true);
            return;
        }
        #[cfg(windows)]
        {
            match Command::new("explorer.exe").arg(path).spawn() {
                Ok(_) => self.set_status("Opened folder in File Explorer.", false),
                Err(error) => {
                    self.set_status(format!("Could not open File Explorer: {error}"), true)
                }
            }
        }
        #[cfg(not(windows))]
        self.set_status(format!("Folder created at {}", path.display()), false);
    }

    fn add_launch_profile(&mut self) {
        let place_id = match self.launch_profile_place_id.trim().parse::<u64>() {
            Ok(value) if value > 0 => value,
            _ => {
                self.set_status("Enter a valid numeric public place ID.", true);
                return;
            }
        };
        let Some(store) = self.launch_profiles.as_mut() else {
            self.set_status("Saved experience storage is unavailable.", true);
            return;
        };
        match store.add_profile(&self.launch_profile_name, place_id) {
            Ok(_) => {
                self.launch_profile_name.clear();
                self.launch_profile_place_id.clear();
                self.set_status("Saved experience profile created.", false);
            }
            Err(error) => self.set_status(error.to_string(), true),
        }
    }

    fn activate_launch_profile(&mut self, id: uuid::Uuid) {
        match self
            .launch_profiles
            .as_mut()
            .map(|store| store.set_active(id))
        {
            Some(Ok(())) => {
                if let Some(place_id) = self
                    .launch_profiles
                    .as_ref()
                    .and_then(LaunchProfileStore::active_profile)
                    .map(|profile| profile.place_id)
                {
                    self.place_id = place_id.to_string();
                }
                self.set_status("Saved experience selected.", false);
            }
            Some(Err(error)) => self.set_status(error.to_string(), true),
            None => self.set_status("Saved experience storage is unavailable.", true),
        }
    }

    fn remove_launch_profile(&mut self, id: uuid::Uuid) {
        match self.launch_profiles.as_mut().map(|store| store.remove(id)) {
            Some(Ok(_)) => self.set_status("Saved experience removed.", false),
            Some(Err(error)) => self.set_status(error.to_string(), true),
            None => self.set_status("Saved experience storage is unavailable.", true),
        }
    }

    fn launch_saved_profile(&mut self, id: uuid::Uuid) {
        self.activate_launch_profile(id);
        self.launch_place();
    }

    fn export_diagnostics(&mut self) {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let profile_count = self.profiles().len();
        // Diagnostic bundles deliberately omit account names and numeric user IDs.
        let active = if self.active_profile().is_some() {
            "Yes"
        } else {
            "No"
        };
        let report = format!(
            "Roblox Phenoix diagnostics\nVersion: {}\nOS: {}\nArchitecture: {}\nTimestamp (UTC): {}\nLocal profile count: {}\nLocal profile selected: {}\nAccount identifiers: Not collected\nData directory: [REDACTED]\nRoblox credentials: Not collected\nProcess memory: Not collected\n",
            env!("CARGO_PKG_VERSION"),
            std::env::consts::OS,
            std::env::consts::ARCH,
            now,
            profile_count,
            active
        );
        let file = ExportText { contents: &report };
        match build_redacted_zip(&[file], &[]) {
            Ok(bytes) => {
                let output_dir = self.data_dir.join("diagnostics");
                if let Err(error) = fs::create_dir_all(&output_dir) {
                    self.set_status(
                        format!("Could not create diagnostics folder: {error}"),
                        true,
                    );
                    return;
                }
                let path = output_dir.join(format!("phenoix-diagnostics-{now}.zip"));
                match fs::write(&path, bytes) {
                    Ok(()) => {
                        self.last_export = Some(path);
                        self.set_status(
                            "Redacted diagnostics archive created. Review it before sharing.",
                            false,
                        );
                    }
                    Err(error) => self.set_status(
                        format!("Could not write diagnostics archive: {error}"),
                        true,
                    ),
                }
            }
            Err(error) => self.set_status(
                format!("Could not create diagnostics archive: {error}"),
                true,
            ),
        }
    }

    fn save_screenshot_directory(&mut self) {
        let value = self.screenshot_dir.trim();
        if value.is_empty() || value.chars().any(char::is_control) {
            self.set_status("Choose a valid screenshot folder path.", true);
            return;
        }
        if let Err(error) = fs::create_dir_all(&self.data_dir) {
            self.set_status(
                format!("Could not access application data folder: {error}"),
                true,
            );
            return;
        }

        let destination = self.data_dir.join("screenshot-directory.txt");
        let temporary = self.data_dir.join(format!(
            "screenshot-directory-{}.tmp",
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos()
        ));
        let backup = self.data_dir.join("screenshot-directory.txt.bak");
        let write_result = (|| -> std::io::Result<()> {
            use std::io::Write as _;
            let mut file = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&temporary)?;
            file.write_all(value.as_bytes())?;
            file.sync_all()?;
            drop(file);

            let had_previous = destination.exists();
            if had_previous {
                let _ = fs::remove_file(&backup);
                fs::rename(&destination, &backup)?;
            }
            if let Err(error) = fs::rename(&temporary, &destination) {
                if had_previous {
                    let _ = fs::rename(&backup, &destination);
                }
                let _ = fs::remove_file(&temporary);
                return Err(error);
            }
            if had_previous {
                let _ = fs::remove_file(&backup);
            }
            Ok(())
        })();

        match write_result {
            Ok(()) => self.set_status("Screenshot folder preference saved.", false),
            Err(error) => {
                self.set_status(format!("Could not save screenshot folder: {error}"), true)
            }
        }
    }

    fn install_data_pack(&mut self) {
        let archive = PathBuf::from(self.pack_archive_path.trim());
        if archive.as_os_str().is_empty() {
            self.pack_error = Some("Enter the full path to a .phenoixpack archive.".to_owned());
            return;
        }
        match phenoix_mods::packs::install_archive(&archive, &self.data_dir, self.pack_kind) {
            Ok(installed) => {
                let name = installed.manifest.name.clone();
                self.pack_error = None;
                self.pack_import = Some(installed);
                self.refresh_pack_backups();
                self.set_status(format!("Installed data-only pack: {name}."), false);
            }
            Err(error) => {
                self.pack_import = None;
                self.pack_error = Some(error.to_string());
                self.set_status("Pack import was rejected. No files were installed.", true);
            }
        }
    }

    fn refresh_pack_backups(&mut self) {
        match phenoix_mods::packs::list_backups(&self.data_dir) {
            Ok(backups) => {
                self.pack_backups = backups;
                self.pack_backup_error = None;
            }
            Err(error) => self.pack_backup_error = Some(error.to_string()),
        }
        self.selected_pack_backup = None;
    }

    fn restore_selected_pack_backup(&mut self) {
        let Some(backup) = self
            .selected_pack_backup
            .and_then(|index| self.pack_backups.get(index))
            .cloned()
        else {
            self.pack_error = Some("Select a saved backup to restore.".to_owned());
            return;
        };

        match phenoix_mods::packs::restore_backup(
            &backup.path,
            &self.data_dir,
            backup.manifest.kind,
        ) {
            Ok(installed) => {
                let name = installed.manifest.name.clone();
                let version = installed.manifest.version.clone();
                self.pack_import = Some(installed);
                self.pack_error = None;
                self.refresh_pack_backups();
                self.set_status(
                    format!("Restored {name} v{version}. The replaced version is now available in the backup list."),
                    false,
                );
            }
            Err(error) => {
                self.pack_error = Some(error.to_string());
                self.set_status(
                    "Backup restore was rejected; the current installed pack was left unchanged.",
                    true,
                );
            }
        }
    }

    fn load_feature_config(&mut self) {
        let feature_id = self.config_feature_id.trim().to_owned();
        let account_id = self
            .accounts
            .as_ref()
            .and_then(AccountStore::active_profile_id);
        let place_id = self
            .launch_profiles
            .as_ref()
            .and_then(LaunchProfileStore::active_profile)
            .map(|profile| profile.place_id);
        let Some(store) = self.config_store.as_ref() else {
            self.config_error = Some(
                self.config_storage_error
                    .clone()
                    .unwrap_or_else(|| "Configuration storage is unavailable.".to_owned()),
            );
            return;
        };

        match store.get_layer(self.config_scope, account_id, place_id, &feature_id) {
            Ok(value) => match serde_json::to_string_pretty(&value) {
                Ok(json) => {
                    self.config_json = json;
                    self.config_error = None;
                    self.config_preview = None;
                    self.set_status("Loaded the selected configuration layer.", false);
                }
                Err(error) => self.config_error = Some(error.to_string()),
            },
            Err(error) => {
                self.config_error = Some(error.to_string());
                self.set_status("Could not load the selected configuration layer.", true);
            }
        }
    }

    fn load_feature_defaults(&mut self) {
        match phenoix_mods::schemas::default_config(self.config_feature_id.trim()) {
            Ok(defaults) => match serde_json::to_string_pretty(&defaults) {
                Ok(json) => {
                    self.config_json = json;
                    self.config_error = None;
                    self.config_preview = None;
                    self.set_status("Loaded the feature's schema defaults.", false);
                }
                Err(error) => self.config_error = Some(error.to_string()),
            },
            Err(error) => self.config_error = Some(error.to_string()),
        }
    }

    fn save_feature_config(&mut self) {
        let feature_id = self.config_feature_id.trim().to_owned();
        let config = match serde_json::from_str::<serde_json::Value>(&self.config_json) {
            Ok(value) => value,
            Err(error) => {
                self.config_error = Some(format!("Invalid JSON: {error}"));
                self.set_status("Configuration was not saved.", true);
                return;
            }
        };
        if !config.is_object() {
            self.config_error = Some("Feature configuration must be a JSON object.".to_owned());
            self.set_status("Configuration was not saved.", true);
            return;
        }

        let account_id = self
            .accounts
            .as_ref()
            .and_then(AccountStore::active_profile_id);
        let place_id = self
            .launch_profiles
            .as_ref()
            .and_then(LaunchProfileStore::active_profile)
            .map(|profile| profile.place_id);
        let defaults = match phenoix_mods::schemas::default_config(&feature_id) {
            Ok(value) => value,
            Err(error) => {
                self.config_error = Some(error.to_string());
                return;
            }
        };
        let Some(store) = self.config_store.as_mut() else {
            self.config_error = Some(
                self.config_storage_error
                    .clone()
                    .unwrap_or_else(|| "Configuration storage is unavailable.".to_owned()),
            );
            return;
        };

        // Validate the full merged candidate before writing Base defaults or the override.
        let candidate = match store.resolve_with_defaults_override(
            self.config_scope,
            account_id,
            place_id,
            &feature_id,
            defaults.clone(),
            config.clone(),
        ) {
            Ok(value) => value,
            Err(error) => {
                self.config_error = Some(error.to_string());
                self.set_status("Configuration was not saved.", true);
                return;
            }
        };
        if let Err(error) = phenoix_mods::schemas::validate_config(&feature_id, &candidate) {
            self.config_error = Some(error.to_string());
            self.set_status("Configuration failed schema or safety validation.", true);
            return;
        }

        match store.save_layer_with_defaults(
            self.config_scope,
            account_id,
            place_id,
            &feature_id,
            defaults,
            config,
        ) {
            Ok(()) => {
                self.config_error = None;
                self.config_preview = None;
                self.set_status("Feature configuration saved and schema-validated.", false);
            }
            Err(error) => {
                self.config_error = Some(error.to_string());
                self.set_status("Configuration was not saved.", true);
            }
        }
    }

    fn preview_feature_config(&mut self) {
        let feature_id = self.config_feature_id.trim();
        let account_id = self
            .accounts
            .as_ref()
            .and_then(AccountStore::active_profile_id);
        let place_id = self
            .launch_profiles
            .as_ref()
            .and_then(LaunchProfileStore::active_profile)
            .map(|profile| profile.place_id);
        let Some(store) = self.config_store.as_ref() else {
            self.config_error = Some(
                self.config_storage_error
                    .clone()
                    .unwrap_or_else(|| "Configuration storage is unavailable.".to_owned()),
            );
            return;
        };
        let defaults = match phenoix_mods::schemas::default_config(feature_id) {
            Ok(value) => value,
            Err(error) => {
                self.config_error = Some(error.to_string());
                return;
            }
        };
        let resolved = match store.resolve_with_defaults(feature_id, account_id, place_id, defaults)
        {
            Ok(value) => value,
            Err(error) => {
                self.config_error = Some(error.to_string());
                return;
            }
        };
        if let Err(error) = phenoix_mods::schemas::validate_config(feature_id, &resolved) {
            self.config_error = Some(error.to_string());
            self.config_preview = None;
            return;
        }
        match serde_json::to_string_pretty(&resolved) {
            Ok(preview) => {
                self.config_preview = Some(preview);
                self.config_error = None;
                self.set_status("Resolved Base → Account → Game configuration.", false);
            }
            Err(error) => self.config_error = Some(error.to_string()),
        }
    }

    fn create_screenshot_effect_copy(&mut self) {
        let source = PathBuf::from(self.effect_source_path.trim());
        if source.as_os_str().is_empty() {
            self.effect_error =
                Some("Enter a source image path or choose one in Screenshot Vault.".to_owned());
            return;
        }
        let output_directory = self.data_dir.join("processed-screenshots");
        match phenoix_mods::screenshot_effects::process_copy(
            &source,
            &output_directory,
            self.effect_preset,
        ) {
            Ok(path) => {
                self.effect_error = None;
                self.effect_output = Some(path);
                self.set_status(
                    "Effect copy created. The source image was not changed.",
                    false,
                );
            }
            Err(error) => {
                self.effect_output = None;
                self.effect_error = Some(error.to_string());
                self.set_status("Could not process the selected image.", true);
            }
        }
    }

    fn compare_fflag_snapshots(&mut self) {
        let before = PathBuf::from(self.fflag_baseline_path.trim());
        let after = PathBuf::from(self.fflag_compare_path.trim());
        if before.as_os_str().is_empty() || after.as_os_str().is_empty() {
            self.fflag_error = Some("Enter both snapshot file paths.".to_owned());
            return;
        }
        match phenoix_mods::fflag::compare_files(&before, &after) {
            Ok(diff) => {
                self.fflag_error = None;
                self.set_status(
                    format!(
                        "Snapshot comparison complete: {} changed keys.",
                        diff.total_changes
                    ),
                    false,
                );
                self.fflag_diff = Some(diff);
            }
            Err(error) => {
                self.fflag_diff = None;
                self.fflag_error = Some(error.to_string());
                self.set_status("Could not compare the selected snapshots.", true);
            }
        }
    }

    fn refresh_screenshots(&mut self) {
        self.screenshot_preview = None;
        self.screenshot_preview_error = None;
        let directory = PathBuf::from(self.screenshot_dir.trim());
        if !directory.is_dir() {
            self.screenshot_entries.clear();
            self.screenshot_scan_error = Some(
                "The selected screenshot folder does not exist. Open the folder to create it, then scan again."
                    .to_owned(),
            );
            self.set_status("Screenshot folder is not available.", true);
            return;
        }

        match scan_screenshot_directory(&directory) {
            Ok((entries, truncated)) => {
                let count = entries.len();
                self.screenshot_entries = entries;
                self.screenshot_scan_error = None;
                self.set_status(
                    if truncated {
                        format!("Found {count} images; recursive scan stopped at a safety limit.")
                    } else {
                        format!(
                            "Found {count} image files in the selected folder and its subfolders."
                        )
                    },
                    false,
                );
            }
            Err(error) => {
                self.screenshot_entries.clear();
                self.screenshot_scan_error = Some(error);
                self.set_status("Could not scan the selected screenshot folder.", true);
            }
        }
    }

    fn preview_screenshot(&mut self, context: &egui::Context, path: &Path) {
        self.screenshot_preview_error = None;
        let selected_directory = PathBuf::from(self.screenshot_dir.trim());

        match load_screenshot_preview(path, &selected_directory) {
            Ok((canonical_path, color_image)) => {
                let texture = context.load_texture(
                    "phenoix-screenshot-preview",
                    color_image,
                    egui::TextureOptions::LINEAR,
                );
                self.screenshot_preview = Some((canonical_path, texture));
                self.set_status(
                    "Screenshot preview loaded. The source image was not changed.",
                    false,
                );
            }
            Err(error) => {
                self.screenshot_preview = None;
                self.screenshot_preview_error = Some(error);
                self.set_status("Could not create a screenshot preview.", true);
            }
        }
    }
    fn show_screenshot_file(&mut self, path: &Path) {
        #[cfg(windows)]
        {
            match Command::new("explorer.exe")
                .arg(format!("/select,{}", path.display()))
                .spawn()
            {
                Ok(_) => self.set_status("Opened screenshot location in File Explorer.", false),
                Err(error) => {
                    self.set_status(format!("Could not open File Explorer: {error}"), true)
                }
            }
        }
        #[cfg(not(windows))]
        self.set_status(format!("Screenshot: {}", path.display()), false);
    }

    fn render_home(&mut self, ui: &mut egui::Ui) {
        let active = self.active_profile();
        ui.label(
            RichText::new("Your Roblox setup, in one place.")
                .size(24.0)
                .strong()
                .color(Color32::from_rgb(237, 233, 225)),
        );
        ui.add_space(4.0);
        ui.label(RichText::new("A native companion launcher. Your account labels stay local; Roblox authentication stays official.").color(Color32::from_rgb(163, 159, 149)));
        ui.add_space(22.0);

        ui.horizontal(|ui| {
            metric_card(
                ui,
                "LOCAL PROFILES",
                &self.profiles().len().to_string(),
                "Metadata only",
            );
            metric_card(ui, "FEATURE MODULES", "12", "Registry and schemas");
            metric_card(ui, "CLIENT ACCESS", "OFFICIAL", "Roblox URI handler");
        });

        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(RichText::new("READY TO PLAY").small().strong().color(Color32::from_rgb(196, 124, 61)));
                ui.add_space(8.0);
                if let Some(profile) = active {
                    ui.label(RichText::new(format!("Selected profile · {} (@{})", profile.display_name, profile.username)).size(18.0).strong());
                    ui.label(RichText::new("This is a local label. It does not sign you into or switch your Roblox account.").small().color(Color32::from_rgb(163, 159, 149)));
                } else {
                    ui.label(RichText::new("No local profile selected").size(18.0).strong());
                    ui.label(RichText::new("Add a profile if you want Phenoix to remember a display name and public user ID.").small().color(Color32::from_rgb(163, 159, 149)));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if primary_button(ui, "Launch Roblox") {
                        self.launch_client();
                    }
                    if ui.button("Open Roblox website").clicked() {
                        self.open_roblox_home();
                    }
                });
                ui.add_space(12.0);
                ui.label(RichText::new("Join a public experience by place ID").small().color(Color32::from_rgb(163, 159, 149)));
                ui.horizontal(|ui| {
                    ui.add_sized([220.0, 34.0], TextEdit::singleline(&mut self.place_id).hint_text("Place ID"));
                    if primary_button(ui, "Play") {
                        self.launch_place();
                    }
                });
            });

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            info_tile(ui, "PRIVATE BY DESIGN", "No passwords or cookies");
            info_tile(ui, "NO CLIENT PATCHES", "No injection or memory writes");
            info_tile(ui, "LOCAL FIRST", "Profiles saved on this PC");
        });
    }

    fn render_accounts(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Account profiles").size(24.0).strong());
        ui.label(RichText::new("Save public identity details as local labels. No Roblox password, cookie, authentication token or login session is stored.").color(Color32::from_rgb(163, 159, 149)));
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ADD A PROFILE")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Username");
                        ui.add_sized(
                            [220.0, 34.0],
                            TextEdit::singleline(&mut self.username).hint_text("Roblox username"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("Display name");
                        ui.add_sized(
                            [220.0, 34.0],
                            TextEdit::singleline(&mut self.display_name).hint_text("Display name"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("User ID");
                        ui.add_sized(
                            [180.0, 34.0],
                            TextEdit::singleline(&mut self.user_id).hint_text("Numeric ID"),
                        );
                    });
                });
                ui.add_space(10.0);
                if primary_button(ui, "Save local profile") {
                    self.add_account();
                }
            });

        ui.add_space(18.0);
        ui.label(
            RichText::new("SAVED PROFILES")
                .small()
                .strong()
                .color(Color32::from_rgb(163, 159, 149)),
        );
        ui.add_space(8.0);

        let profiles = self.profiles();
        let active_id = self
            .accounts
            .as_ref()
            .and_then(AccountStore::active_profile_id);
        if profiles.is_empty() {
            empty_panel(
                ui,
                "No profiles saved yet",
                "Add a profile above. Phenoix only stores the values you enter.",
            );
        }
        for profile in profiles {
            egui::Frame::new()
                .fill(Color32::from_rgb(25, 25, 23))
                .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&profile.display_name).strong().size(16.0));
                            ui.label(
                                RichText::new(format!(
                                    "@{} · ID {}",
                                    profile.username, profile.user_id
                                ))
                                .small()
                                .color(Color32::from_rgb(163, 159, 149)),
                            );
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Delete").clicked() {
                                self.remove_account(profile.id);
                            }
                            if active_id == Some(profile.id) {
                                ui.label(
                                    RichText::new("SELECTED")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(196, 124, 61)),
                                );
                            } else if ui.button("Select").clicked() {
                                self.activate_account(profile.id);
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
    }

    fn render_screenshots(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Screenshot Vault").size(24.0).strong());
        ui.label(
            RichText::new("Browse image files in the folder you selected. Phenoix does not scan Roblox installation folders or read image contents during indexing.")
                .color(Color32::from_rgb(163, 159, 149)),
        );
        ui.add_space(14.0);
        ui.label(
            RichText::new(self.screenshot_dir.clone())
                .monospace()
                .small(),
        );
        ui.horizontal(|ui| {
            if primary_button(ui, "Scan selected folder") {
                self.refresh_screenshots();
            }
            if ui.button("Open folder").clicked() {
                self.open_folder(Path::new(&self.screenshot_dir).to_path_buf().as_path());
            }
        });
        if let Some(error) = &self.screenshot_scan_error {
            ui.add_space(8.0);
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        ui.add_space(12.0);
        if self.screenshot_entries.is_empty() && self.screenshot_scan_error.is_none() {
            empty_panel(
                ui,
                "No scan results yet",
                "Choose a screenshot folder in Settings and scan it to list PNG, JPG, WEBP, BMP and GIF files.",
            );
        }
        for entry in self.screenshot_entries.clone() {
            egui::Frame::new()
                .fill(Color32::from_rgb(25, 25, 23))
                .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
                .corner_radius(egui::CornerRadius::same(6))
                .inner_margin(10.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.name).strong());
                            if ui.button("Use for effects").clicked() {
                                self.effect_source_path = entry.path.to_string_lossy().into_owned();
                                self.section = Section::Modules;
                            }
                            if ui.button("Preview").clicked() {
                                self.preview_screenshot(ui.ctx(), &entry.path);
                            }
                        });
                        ui.label(
                            RichText::new(format!(
                                "{} · modified {} · {}",
                                format_bytes(entry.size_bytes),
                                entry.modified_unix,
                                entry.path.display()
                            ))
                            .small()
                            .color(Color32::from_rgb(163, 159, 149)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Show").clicked() {
                                self.show_screenshot_file(&entry.path);
                            }
                        });
                    });
                });
            ui.add_space(5.0);
        }
        if let Some(error) = &self.screenshot_preview_error {
            ui.add_space(8.0);
            ui.colored_label(Color32::LIGHT_RED, error);
        }

        let mut close_preview = false;
        if let Some((path, texture)) = &self.screenshot_preview {
            ui.add_space(12.0);
            egui::Frame::new()
                .fill(Color32::from_rgb(25, 25, 23))
                .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "PREVIEW · {}",
                                path.file_name().unwrap_or_default().to_string_lossy()
                            ))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(196, 124, 61)),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            close_preview = ui.button("Close preview").clicked();
                        });
                    });
                    ui.add_space(8.0);
                    ui.image((texture.id(), texture.size_vec2()));
                });
        }
        if close_preview {
            self.screenshot_preview = None;
        }

        ui.add_space(10.0);
        ui.label(
            RichText::new("Read-only recursive index, depth capped at 5 and 500 files. Previews are loaded only when requested, limited to 32 MiB per source file and 4096 × 4096 pixels, then downscaled. Watch mode is not implemented.")
                .small()
                .color(Color32::from_rgb(163, 159, 149)),
        );
    }

    fn render_modules(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Feature library").size(24.0).strong());
        ui.label(
            RichText::new("The registry and JSON configuration schemas are embedded. Every row shows the actual runtime status; written specifications are not presented as finished features.")
                .color(Color32::from_rgb(163, 159, 149)),
        );
        ui.add_space(14.0);

        let features = [
            (
                "Frame Pacer",
                "Advisory settings only; no Roblox client cap or ETW telemetry.",
                "Planned",
            ),
            (
                "Phenoix Asset Packs",
                "Hash-checked data-only theme archive import.",
                "Basic import",
            ),
            (
                "FFlag Catalogue",
                "Compare user-selected JSON snapshots; read-only.",
                "Basic viewer",
            ),
            (
                "Audio Bus",
                "Reads and sets the official Roblox Player Core Audio session volume.",
                "Implemented",
            ),
            (
                "Screenshot Effects",
                "Non-destructive image presets written to new PNG files.",
                "Basic",
            ),
            (
                "Input Guard",
                "Opt-in LWIN/RWIN suppression only while official Roblox Player is foreground.",
                "Source implemented",
            ),
            (
                "Activity Sanitiser",
                "Local Discord Rich Presence with privacy filtering; server links never emitted.",
                "Source implemented",
            ),
            (
                "Screenshot Vault",
                "Index and open images in a user-selected folder.",
                "Basic gallery",
            ),
            (
                "Network Helper",
                "TCP checks against three fixed Roblox HTTPS endpoints.",
                "Implemented",
            ),
            (
                "Crash Forensics",
                "Opt-in, redacted diagnostics ZIP export.",
                "Basic",
            ),
            (
                "RAM Parker",
                "Optional reversible below-normal priority for the official Roblox Player.",
                "Basic",
            ),
            (
                "Modpack Profiles",
                "Hash-checked JSON-only profile archive import.",
                "Basic import",
            ),
        ];

        for (index, (name, description, state)) in features.into_iter().enumerate() {
            egui::Frame::new()
                .fill(Color32::from_rgb(25, 25, 23))
                .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:02}", index + 1))
                                .monospace()
                                .color(Color32::from_rgb(196, 124, 61)),
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).strong());
                            ui.label(
                                RichText::new(description)
                                    .small()
                                    .color(Color32::from_rgb(163, 159, 149)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let color = if state == "Implemented"
                                || state == "Basic"
                                || state == "Basic gallery"
                                || state == "Basic viewer"
                                || state == "Basic import"
                            {
                                Color32::from_rgb(133, 176, 137)
                            } else {
                                Color32::from_rgb(196, 124, 61)
                            };
                            ui.label(RichText::new(state).small().color(color));
                        });
                    });
                });
            ui.add_space(6.0);
        }

        ui.add_space(12.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("PHENOIX DATA PACKS").small().strong().color(Color32::from_rgb(196, 124, 61)));
                ui.label(
                    RichText::new("Import themes or profile data from a .phenoixpack ZIP. Archives are unsigned; SHA-256 checks integrity only, not publisher identity. Files are never executed.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                ui.add(TextEdit::singleline(&mut self.pack_archive_path).hint_text("Full path to .phenoixpack archive"));
                egui::ComboBox::from_label("Pack type")
                    .selected_text(self.pack_kind.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.pack_kind, phenoix_mods::packs::PackKind::Theme, "Phenoix theme assets");
                        ui.selectable_value(&mut self.pack_kind, phenoix_mods::packs::PackKind::Profile, "Modpack profile data");
                    });
                if primary_button(ui, "Verify and install data pack") {
                    self.install_data_pack();
                }
                if let Some(error) = &self.pack_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                ui.add_space(12.0);
                ui.label(
                    RichText::new("SAVED PREVIOUS VERSIONS")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                if let Some(error) = &self.pack_backup_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                } else if self.pack_backups.is_empty() {
                    ui.label(
                        RichText::new("No previous pack versions are currently saved.")
                            .small()
                            .color(Color32::from_rgb(163, 159, 149)),
                    );
                } else {
                    let selected_text = self
                        .selected_pack_backup
                        .and_then(|index| self.pack_backups.get(index))
                        .map(|backup| {
                            format!(
                                "{} v{} · {}",
                                backup.manifest.name,
                                backup.manifest.version,
                                backup.manifest.kind.label()
                            )
                        })
                        .unwrap_or_else(|| "Select a previous version".to_owned());
                    egui::ComboBox::from_id_salt("saved-pack-backups")
                        .selected_text(selected_text)
                        .show_ui(ui, |ui| {
                            for (index, backup) in self.pack_backups.iter().enumerate() {
                                ui.selectable_value(
                                    &mut self.selected_pack_backup,
                                    Some(index),
                                    format!(
                                        "{} v{} · {}",
                                        backup.manifest.name,
                                        backup.manifest.version,
                                        backup.manifest.kind.label()
                                    ),
                                );
                            }
                        });
                    if self.selected_pack_backup.is_some()
                        && primary_button(ui, "Restore selected saved version")
                    {
                        self.restore_selected_pack_backup();
                    }
                }

                if let Some(installed) = &self.pack_import {
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!(
                            "Installed · {} v{} · {} file(s)",
                            installed.manifest.name,
                            installed.manifest.version,
                            installed.manifest.files.len()
                        ))
                        .strong()
                        .color(Color32::from_rgb(133, 176, 137)),
                    );
                    ui.label(RichText::new(installed.path.display().to_string()).small().monospace());
                    if let Some(backup) = &installed.backup_path {
                        ui.label(
                            RichText::new(format!("Previous version backed up at {}", backup.display()))
                                .small()
                                .color(Color32::from_rgb(163, 159, 149)),
                        );
                    }
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("SCREENSHOT EFFECTS").small().strong().color(Color32::from_rgb(196, 124, 61)));
                ui.label(
                    RichText::new("Apply a preset to a user-selected image. The source file is never overwritten.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                ui.add(TextEdit::singleline(&mut self.effect_source_path).hint_text("Full path to image file"));
                egui::ComboBox::from_label("Effect preset")
                    .selected_text(self.effect_preset.label())
                    .show_ui(ui, |ui| {
                        for preset in phenoix_mods::screenshot_effects::ScreenshotEffect::ALL {
                            ui.selectable_value(&mut self.effect_preset, preset, preset.label());
                        }
                    });
                if primary_button(ui, "Create effect copy") {
                    self.create_screenshot_effect_copy();
                }
                if let Some(error) = &self.effect_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if let Some(path) = &self.effect_output {
                    ui.label(RichText::new(format!("Saved: {}", path.display())).small().color(Color32::from_rgb(133, 176, 137)));
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("READ-ONLY FFLAG CATALOGUE").small().strong().color(Color32::from_rgb(196, 124, 61)));
                ui.label(
                    RichText::new("Compare two JSON snapshots you choose. Phenoix does not search for or write Roblox configuration.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                ui.add_space(8.0);
                ui.label("Baseline JSON path");
                ui.add(TextEdit::singleline(&mut self.fflag_baseline_path).hint_text("Path to first JSON snapshot"));
                ui.label("Comparison JSON path");
                ui.add(TextEdit::singleline(&mut self.fflag_compare_path).hint_text("Path to second JSON snapshot"));
                if primary_button(ui, "Compare snapshots") {
                    self.compare_fflag_snapshots();
                }
                if let Some(error) = &self.fflag_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if let Some(diff) = &self.fflag_diff {
                    ui.add_space(8.0);
                    ui.label(RichText::new(format!(
                        "{} differences{}",
                        diff.total_changes,
                        if diff.truncated { " · showing first 500" } else { "" }
                    )).strong());
                    for change in &diff.changes {
                        let (label, color) = match change.kind {
                            phenoix_mods::fflag::ChangeKind::Added => ("ADDED", Color32::from_rgb(133, 176, 137)),
                            phenoix_mods::fflag::ChangeKind::Removed => ("REMOVED", Color32::LIGHT_RED),
                            phenoix_mods::fflag::ChangeKind::Changed => ("CHANGED", Color32::from_rgb(196, 124, 61)),
                        };
                        let before = change.before.as_ref().map(ToString::to_string).unwrap_or_else(|| "—".to_owned());
                        let after = change.after.as_ref().map(ToString::to_string).unwrap_or_else(|| "—".to_owned());
                        ui.label(RichText::new(format!("{label}  {}", change.key)).strong().color(color));
                        ui.label(RichText::new(format!("{before}  →  {after}")).monospace().small().color(Color32::from_rgb(163, 159, 149)));
                    }
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("NETWORK HELPER").small().strong().color(Color32::from_rgb(196, 124, 61)));
                ui.label(RichText::new("Tests TCP connectivity to three fixed public Roblox HTTPS endpoints. No port scanning or host discovery.").small().color(Color32::from_rgb(163, 159, 149)));
                ui.add_space(8.0);
                if self.network_receiver.is_some() {
                    ui.label(RichText::new("Checking DNS and TCP connectivity…").small().color(Color32::from_rgb(163, 159, 149)));
                } else if primary_button(ui, "Test Roblox endpoints") {
                    self.start_network_probe(ui.ctx().clone());
                }
                if let Some(results) = &self.network_results {
                    ui.add_space(8.0);
                    for result in results {
                        let (label, color) = match result.status {
                            phenoix_mods::network::ProbeStatus::Connected => ("CONNECTED", Color32::from_rgb(133, 176, 137)),
                            phenoix_mods::network::ProbeStatus::DnsFailed => ("DNS FAILED", Color32::LIGHT_RED),
                            phenoix_mods::network::ProbeStatus::Unreachable => ("UNREACHABLE", Color32::LIGHT_RED),
                        };
                        let latency = result.elapsed.map(|value| format!("{} ms", value.as_millis())).unwrap_or_else(|| "—".to_owned());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("{}:{}", result.host, result.port)).monospace().small());
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                ui.label(RichText::new(format!("{label} · {latency}")).small().color(color));
                            });
                        });
                    }
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("AUDIO BUS").small().strong().color(Color32::from_rgb(196, 124, 61)));
                ui.label(
                    RichText::new("Read and adjust the official Roblox Player's active Windows audio session. The system master volume and other applications are never changed.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                #[cfg(windows)]
                {
                    ui.horizontal(|ui| {
                        ui.label(format!("Roblox volume · {:.0}%", self.audio_volume_percent));
                        ui.add(
                            egui::Slider::new(&mut self.audio_volume_percent, 0.0..=100.0)
                                .step_by(1.0)
                                .show_value(false),
                        );
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Read current volume").clicked() {
                            self.read_roblox_audio_volume();
                        }
                        if primary_button(ui, "Apply to Roblox") {
                            self.apply_roblox_audio_volume();
                        }
                        if ui.button("Open Windows mixer").clicked() {
                            self.open_audio_settings();
                        }
                    });
                    if let Some(error) = &self.audio_error {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                }
                #[cfg(not(windows))]
                if primary_button(ui, "Open Windows app volume settings") {
                    self.open_audio_settings();
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("RAM PARKER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.label(
                    RichText::new(
                        "Optional: lower the exact Roblox Player process to Windows below-normal priority. This can reduce game responsiveness. No process memory, game files, threads or client settings are changed. Phenoix restores the previous priority on normal close; forced termination may require a manual reset in Task Manager.",
                    )
                    .small()
                    .color(Color32::from_rgb(163, 159, 149)),
                );
                #[cfg(windows)]
                {
                    if self.priority_session.is_some() {
                        if primary_button(ui, "Restore original Roblox priority") {
                            self.restore_roblox_priority();
                        }
                    } else if primary_button(ui, "Lower priority for this session") {
                        self.lower_roblox_priority();
                    }
                }
                #[cfg(not(windows))]
                ui.label(
                    RichText::new("Available in Windows builds only.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
            });
        ui.add_space(12.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("INPUT GUARD")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.label(
                    RichText::new("Explicitly suppresses only the left/right Windows keys while the official Roblox Player owns the foreground. Other keys are passed straight through and are never logged or stored.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                #[cfg(windows)]
                {
                    let active = self.input_guard.is_some();
                    if primary_button(
                        ui,
                        if active { "Disable Input Guard" } else { "Enable Input Guard" },
                    ) {
                        self.toggle_input_guard();
                    }
                    ui.label(
                        RichText::new(if active { "ACTIVE · foreground-scoped" } else { "OFF · no keyboard hook installed" })
                            .small()
                            .color(if active {
                                Color32::from_rgb(133, 176, 137)
                            } else {
                                Color32::from_rgb(163, 159, 149)
                            }),
                    );
                }
                #[cfg(not(windows))]
                ui.label(
                    RichText::new("Available in Windows builds only.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
            });

        ui.add_space(12.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ACTIVITY SANITISER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.label(
                    RichText::new("Uses Discord's local desktop IPC. It never reads Discord credentials and never sends server or private-server links.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                #[cfg(windows)]
                {
                    ui.horizontal(|ui| {
                        ui.label("Discord Application ID");
                        ui.add_sized(
                            [260.0, 30.0],
                            TextEdit::singleline(&mut self.presence_app_id)
                                .hint_text("17–20 digits"),
                        );
                    });
                    ui.horizontal(|ui| {
                        ui.label("Activity label");
                        ui.add_sized(
                            [260.0, 30.0],
                            TextEdit::singleline(&mut self.presence_place_label)
                                .hint_text("Optional experience name"),
                        );
                    });
                    egui::ComboBox::from_id_salt("presence-privacy")
                        .selected_text(match self.presence_privacy.as_str() {
                            "full" => "Full (no links collected)",
                            "hide_place_id" => "Hide place ID",
                            "hidden" => "Hidden",
                            _ => "Hide server links",
                        })
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.presence_privacy, "full".to_owned(), "Full (server links are never sent)");
                            ui.selectable_value(&mut self.presence_privacy, "hide_place_id".to_owned(), "Hide place ID");
                            ui.selectable_value(&mut self.presence_privacy, "hidden".to_owned(), "Hidden");
                        });
                    ui.horizontal(|ui| {
                        ui.checkbox(&mut self.presence_show_place_name, "Show place name");
                        ui.checkbox(&mut self.presence_show_place_id, "Show place ID");
                        ui.checkbox(&mut self.presence_show_username, "Show account username");
                    });
                    ui.horizontal(|ui| {
                        if primary_button(ui, "Set Discord Presence") {
                            self.set_discord_presence();
                        }
                        if ui.button("Clear Presence").clicked() {
                            self.clear_discord_presence();
                        }
                    });
                    ui.label(
                        RichText::new(if self.presence_session.is_some() {
                            "CONNECTED · local Discord IPC"
                        } else {
                            "DISCONNECTED · no IPC session held"
                        })
                        .small()
                        .color(if self.presence_session.is_some() {
                            Color32::from_rgb(133, 176, 137)
                        } else {
                            Color32::from_rgb(163, 159, 149)
                        }),
                    );
                    if let Some(error) = &self.presence_error {
                        ui.colored_label(Color32::LIGHT_RED, error);
                    }
                    ui.hyperlink_to("Create your Discord application ID", "https://discord.com/developers/applications");
                }
                #[cfg(not(windows))]
                ui.label(
                    RichText::new("Available in Windows builds only.")
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
            });
    }

    #[cfg(windows)]
    fn toggle_input_guard(&mut self) {
        if self.input_guard.is_some() {
            self.input_guard = None;
            self.set_status(
                "Input Guard disabled; the keyboard hook has been removed.",
                false,
            );
            return;
        }

        match phenoix_win32::input_guard::InputGuardSession::install() {
            Ok(session) => {
                self.input_guard = Some(session);
                self.set_status(
                    "Input Guard enabled. Only left/right Windows keys are suppressed while the official Roblox Player is foreground.",
                    false,
                );
            }
            Err(error) => self.set_status(format!("Could not enable Input Guard: {error}"), true),
        }
    }

    #[cfg(windows)]
    fn set_discord_presence(&mut self) {
        if self.presence_privacy == "hidden" {
            self.clear_discord_presence();
            self.set_status(
                "Presence privacy is set to Hidden; Discord activity was cleared.",
                false,
            );
            return;
        }

        let app_id = self.presence_app_id.trim().to_owned();
        if !phenoix_win32::presence::is_valid_application_id(&app_id) {
            self.presence_error = Some(
                "Enter the 17–20 digit Application ID from your own Discord developer application."
                    .to_owned(),
            );
            self.set_status("Discord Application ID is invalid.", true);
            return;
        }

        if self
            .presence_session
            .as_ref()
            .is_some_and(|session| session.application_id() != app_id)
        {
            self.presence_session = None;
        }

        if self.presence_session.is_none() {
            match phenoix_win32::presence::DiscordPresenceSession::connect(&app_id) {
                Ok(session) => self.presence_session = Some(session),
                Err(error) => {
                    self.presence_error = Some(error.to_string());
                    self.set_status(format!("Could not connect to Discord: {error}"), true);
                    return;
                }
            }
        }

        let details =
            if self.presence_show_place_name && !self.presence_place_label.trim().is_empty() {
                format!("Playing {}", self.presence_place_label.trim())
            } else {
                "Playing Roblox".to_owned()
            };

        let mut state_parts = Vec::new();
        if self.presence_show_place_id && self.presence_privacy != "hide_place_id" {
            if let Some(place_id) = self
                .place_id
                .trim()
                .parse::<u64>()
                .ok()
                .filter(|place_id| *place_id > 0)
            {
                state_parts.push(format!("Experience ID: {place_id}"));
            }
        }
        if self.presence_show_username && !self.username.trim().is_empty() {
            state_parts.push(format!("Account: {}", self.username.trim()));
        }
        let state = (!state_parts.is_empty()).then(|| state_parts.join(" · "));

        let result = self
            .presence_session
            .as_mut()
            .ok_or_else(|| "Discord session disappeared.".to_owned())
            .and_then(|session| {
                session
                    .set_activity(&details, state.as_deref())
                    .map_err(|error| error.to_string())
            });

        match result {
            Ok(()) => {
                self.presence_error = None;
                let _ = fs::write(self.data_dir.join("discord-application-id.txt"), &app_id);
                self.set_status(
                    "Discord Rich Presence updated. Server/private-server links are never sent.",
                    false,
                );
            }
            Err(error) => {
                self.presence_session = None;
                self.presence_error = Some(error.clone());
                self.set_status(format!("Could not update Discord presence: {error}"), true);
            }
        }
    }

    #[cfg(windows)]
    fn clear_discord_presence(&mut self) {
        if let Some(mut session) = self.presence_session.take() {
            if let Err(error) = session.clear_activity() {
                self.presence_error = Some(error.to_string());
            } else {
                self.presence_error = None;
            }
        }
    }

    fn render_configuration(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Feature configuration").size(24.0).strong());
        ui.label(
            RichText::new("Configure Phenoix-owned feature settings using Base → Account → Game inheritance. Values are local JSON data and never written into Roblox files.")
                .color(Color32::from_rgb(163, 159, 149)),
        );
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("CONFIGURATION TARGET")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Feature ID");
                        ui.add_sized(
                            [220.0, 34.0],
                            TextEdit::singleline(&mut self.config_feature_id)
                                .hint_text("e.g. frame_pacer"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("Layer");
                        egui::ComboBox::from_id_salt("configuration-scope")
                            .selected_text(match self.config_scope {
                                ConfigScope::Base => "Base",
                                ConfigScope::Account => "Account",
                                ConfigScope::Game => "Game",
                            })
                            .show_ui(ui, |ui| {
                                ui.selectable_value(
                                    &mut self.config_scope,
                                    ConfigScope::Base,
                                    "Base",
                                );
                                ui.selectable_value(
                                    &mut self.config_scope,
                                    ConfigScope::Account,
                                    "Account",
                                );
                                ui.selectable_value(
                                    &mut self.config_scope,
                                    ConfigScope::Game,
                                    "Game",
                                );
                            });
                    });
                });
                ui.add_space(6.0);
                let account = self
                    .active_profile()
                    .map(|profile| format!("{} (@{})", profile.display_name, profile.username))
                    .unwrap_or_else(|| "No selected account".to_owned());
                let game = self
                    .launch_profiles
                    .as_ref()
                    .and_then(LaunchProfileStore::active_profile)
                    .map(|profile| format!("{} · place {}", profile.name, profile.place_id))
                    .unwrap_or_else(|| "No selected experience".to_owned());
                ui.label(
                    RichText::new(format!("Account layer: {account}"))
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                ui.label(
                    RichText::new(format!("Game layer: {game}"))
                        .small()
                        .color(Color32::from_rgb(163, 159, 149)),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("JSON OBJECT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.add(
                    TextEdit::multiline(&mut self.config_json)
                        .code_editor()
                        .desired_width(f32::INFINITY)
                        .desired_rows(9),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("Load schema defaults").clicked() {
                        self.load_feature_defaults();
                    }
                    if ui.button("Load layer").clicked() {
                        self.load_feature_config();
                    }
                    if primary_button(ui, "Save layer") {
                        self.save_feature_config();
                    }
                    if ui.button("Preview resolved config").clicked() {
                        self.preview_feature_config();
                    }
                });
                if let Some(error) = &self.config_error {
                    ui.add_space(6.0);
                    ui.colored_label(Color32::LIGHT_RED, error);
                }
                if let Some(preview) = &self.config_preview {
                    ui.add_space(12.0);
                    ui.label(
                        RichText::new("RESOLVED: BASE → ACCOUNT → GAME")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(196, 124, 61)),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(preview).monospace());
                        });
                }
            });

        if let Some(error) = &self.config_storage_error {
            ui.add_space(10.0);
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Configuration storage error: {error}"),
            );
        }
    }

    fn render_profiles(&mut self, ui: &mut egui::Ui) {
        ui.label(
            RichText::new("Saved experience profiles")
                .size(24.0)
                .strong(),
        );
        ui.label(RichText::new("Save named shortcuts to public Roblox experiences. Each profile contains a display name and numeric place ID only — no private-server access codes or account credentials.").color(Color32::from_rgb(163, 159, 149)));
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(25, 25, 23))
            .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("CREATE A SAVED EXPERIENCE")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(196, 124, 61)),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Name");
                        ui.add_sized(
                            [260.0, 34.0],
                            TextEdit::singleline(&mut self.launch_profile_name)
                                .hint_text("e.g. Favourite game"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("Public place ID");
                        ui.add_sized(
                            [200.0, 34.0],
                            TextEdit::singleline(&mut self.launch_profile_place_id)
                                .hint_text("Numeric place ID"),
                        );
                    });
                });
                ui.add_space(10.0);
                if primary_button(ui, "Save experience") {
                    self.add_launch_profile();
                }
            });

        ui.add_space(18.0);
        ui.label(
            RichText::new("SAVED EXPERIENCES")
                .small()
                .strong()
                .color(Color32::from_rgb(163, 159, 149)),
        );
        ui.add_space(8.0);
        let profiles = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let active_id = self
            .launch_profiles
            .as_ref()
            .and_then(LaunchProfileStore::active_profile_id);
        if profiles.is_empty() {
            empty_panel(
                ui,
                "No saved experiences yet",
                "Add a public place ID above to create a one-click launch shortcut.",
            );
        }
        for profile in profiles {
            egui::Frame::new()
                .fill(Color32::from_rgb(25, 25, 23))
                .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&profile.name).strong().size(16.0));
                            ui.label(
                                RichText::new(format!("Public place ID · {}", profile.place_id))
                                    .small()
                                    .color(Color32::from_rgb(163, 159, 149)),
                            );
                        });
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            if ui.button("Delete").clicked() {
                                self.remove_launch_profile(profile.id);
                            }
                            if ui.button("Launch").clicked() {
                                self.launch_saved_profile(profile.id);
                            }
                            if active_id == Some(profile.id) {
                                ui.label(
                                    RichText::new("SELECTED")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(196, 124, 61)),
                                );
                            } else if ui.button("Select").clicked() {
                                self.activate_launch_profile(profile.id);
                            }
                        });
                    });
                });
            ui.add_space(6.0);
        }
        if let Some(error) = &self.launch_profile_error {
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Profile storage error: {error}"),
            );
        }
    }

    fn render_diagnostics(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Diagnostics").size(24.0).strong());
        ui.label(RichText::new("Create a small, opt-in diagnostic bundle. Phenoix does not collect process memory, Roblox cookies, passwords or hardware IDs.").color(Color32::from_rgb(163, 159, 149)));
        ui.add_space(16.0);
        egui::Frame::new().fill(Color32::from_rgb(25, 25, 23)).stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui, |ui| {
            ui.label(RichText::new("REDACTED EXPORT").small().strong().color(Color32::from_rgb(196, 124, 61)));
            ui.add_space(6.0);
            ui.label("Includes application version, OS architecture, selected-profile count and timestamp.");
            ui.label(RichText::new("Review the archive before sharing it with anyone.").small().color(Color32::from_rgb(163, 159, 149)));
            ui.add_space(12.0);
            if primary_button(ui, "Create diagnostics ZIP") {
                self.export_diagnostics();
            }
            if let Some(path) = &self.last_export {
                ui.add_space(8.0);
                ui.label(RichText::new(format!("Created: {}", path.display())).small().color(Color32::from_rgb(133, 176, 137)));
            }
        });
    }

    fn render_settings(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Settings").size(24.0).strong());
        ui.label(
            RichText::new("Local storage and quick access.")
                .color(Color32::from_rgb(163, 159, 149)),
        );
        ui.add_space(16.0);
        egui::Frame::new().fill(Color32::from_rgb(25, 25, 23)).stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui, |ui| {
            ui.label(RichText::new("APPLICATION DATA").small().strong().color(Color32::from_rgb(196, 124, 61)));
            ui.label(RichText::new(self.data_dir.display().to_string()).monospace());
            ui.horizontal(|ui| {
                if ui.button("Open data folder").clicked() {
                    self.open_folder(&self.data_dir.clone());
                }
                if ui.button("Open screenshot folder").clicked() {
                    self.open_folder(Path::new(&self.screenshot_dir).to_path_buf().as_path());
                }
                if ui.button("Save screenshot location").clicked() {
                    self.save_screenshot_directory();
                }
            });
            ui.add_space(12.0);
            ui.label(RichText::new("SCREENSHOT LOCATION").small().strong().color(Color32::from_rgb(196, 124, 61)));
            ui.add_sized([520.0, 34.0], TextEdit::singleline(&mut self.screenshot_dir));
            ui.label(RichText::new("This folder is user-selected. Phenoix does not read the Roblox installation directory.").small().color(Color32::from_rgb(163, 159, 149)));
        });
        if let Some(error) = &self.storage_error {
            ui.add_space(10.0);
            ui.colored_label(Color32::LIGHT_RED, format!("Storage error: {error}"));
        }
    }
}

impl eframe::App for PhenoixApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.collect_network_probe();
        let bg = Color32::from_rgb(17, 17, 15);
        let panel = Color32::from_rgb(24, 24, 22);
        let elevated = Color32::from_rgb(32, 32, 29);
        let border = Color32::from_rgb(52, 51, 47);
        let text = Color32::from_rgb(233, 231, 225);
        let muted = Color32::from_rgb(154, 151, 142);
        let copper = Color32::from_rgb(196, 124, 61);
        ui.ctx().set_visuals(egui::Visuals::dark());

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg).inner_margin(18.0))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("PHENOIX").strong().size(19.0).color(text));
                    ui.label(
                        RichText::new("NATIVE WINDOWS COMPANION")
                            .small()
                            .color(muted),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("v".to_owned() + env!("CARGO_PKG_VERSION"))
                                .monospace()
                                .small()
                                .color(muted),
                        );
                    });
                });
                ui.add_space(12.0);
                ui.separator();
                ui.add_space(12.0);
                ui.horizontal_wrapped(|ui| {
                    for (section, label) in Section::ALL {
                        let selected = self.section == section;
                        let response = ui.add(
                            egui::Button::new(RichText::new(label).color(if selected {
                                copper
                            } else {
                                text
                            }))
                            .fill(if selected { elevated } else { panel })
                            .stroke(Stroke::new(1.0, if selected { copper } else { border }))
                            .corner_radius(egui::CornerRadius::same(5)),
                        );
                        if response.clicked() {
                            self.section = section;
                        }
                    }
                });
                ui.add_space(22.0);
                ui.label(
                    RichText::new(self.section.title())
                        .size(22.0)
                        .strong()
                        .color(text),
                );
                ui.add_space(12.0);

                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| match self.section {
                        Section::Home => self.render_home(ui),
                        Section::Accounts => self.render_accounts(ui),
                        Section::Modules => self.render_modules(ui),
                        Section::Profiles => self.render_profiles(ui),
                        Section::Configuration => self.render_configuration(ui),
                        Section::Screenshots => self.render_screenshots(ui),
                        Section::Diagnostics => self.render_diagnostics(ui),
                        Section::Settings => self.render_settings(ui),
                    });

                ui.add_space(10.0);
                ui.separator();
                ui.horizontal(|ui| {
                    let status_color = if self.status_is_error {
                        Color32::LIGHT_RED
                    } else {
                        Color32::from_rgb(133, 176, 137)
                    };
                    ui.label(RichText::new(&self.status).small().color(status_color));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new("NO INJECTION · NO CLIENT PATCHES")
                                .monospace()
                                .small()
                                .color(muted),
                        );
                    });
                });
            });
    }
}

fn data_directory() -> PathBuf {
    if let Ok(executable) = std::env::current_exe() {
        if let Some(parent) = executable.parent() {
            if parent.join("portable.flag").exists() {
                return parent.join("phenoix_data");
            }
        }
    }
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("RobloxPhenoix")
}

fn dirs_pictures() -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("Pictures")
}

fn format_bytes(bytes: u64) -> String {
    const KIB: u64 = 1024;
    const MIB: u64 = KIB * 1024;
    if bytes >= MIB {
        format!("{:.1} MiB", bytes as f64 / MIB as f64)
    } else if bytes >= KIB {
        format!("{:.1} KiB", bytes as f64 / KIB as f64)
    } else {
        format!("{bytes} B")
    }
}

fn primary_button(ui: &mut egui::Ui, label: &str) -> bool {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .strong()
                .color(Color32::from_rgb(17, 17, 15)),
        )
        .fill(Color32::from_rgb(196, 124, 61))
        .corner_radius(egui::CornerRadius::same(5)),
    )
    .clicked()
}

fn metric_card(ui: &mut egui::Ui, title: &str, value: &str, caption: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(25, 25, 23))
        .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(12.0)
        .show(ui, |ui| {
            ui.set_min_width(190.0);
            ui.label(
                RichText::new(title)
                    .small()
                    .strong()
                    .color(Color32::from_rgb(163, 159, 149)),
            );
            ui.label(
                RichText::new(value)
                    .size(23.0)
                    .strong()
                    .color(Color32::from_rgb(237, 233, 225)),
            );
            ui.label(
                RichText::new(caption)
                    .small()
                    .color(Color32::from_rgb(163, 159, 149)),
            );
        });
}

fn info_tile(ui: &mut egui::Ui, title: &str, caption: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(25, 25, 23))
        .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
        .corner_radius(egui::CornerRadius::same(6))
        .inner_margin(10.0)
        .show(ui, |ui| {
            ui.label(
                RichText::new(title)
                    .strong()
                    .small()
                    .color(Color32::from_rgb(196, 124, 61)),
            );
            ui.label(
                RichText::new(caption)
                    .small()
                    .color(Color32::from_rgb(163, 159, 149)),
            );
        });
}

fn empty_panel(ui: &mut egui::Ui, title: &str, description: &str) {
    egui::Frame::new()
        .fill(Color32::from_rgb(25, 25, 23))
        .stroke(Stroke::new(1.0, Color32::from_rgb(54, 52, 47)))
        .corner_radius(egui::CornerRadius::same(7))
        .inner_margin(16.0)
        .show(ui, |ui| {
            ui.label(RichText::new(title).strong());
            ui.label(
                RichText::new(description)
                    .small()
                    .color(Color32::from_rgb(163, 159, 149)),
            );
        });
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();

    #[cfg(windows)]
    {
        if args.iter().any(|argument| argument == "--ui") {
            let parent_pid = args
                .windows(2)
                .find(|pair| pair[0] == "--parent-pid")
                .and_then(|pair| pair[1].parse::<u32>().ok())
                .ok_or_else(|| {
                    std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        "UI worker requires a valid broker parent process ID",
                    )
                })?;
            phenoix_win32::broker::validate_ui_parent(parent_pid)?;
            let nonce = std::env::var("PHENOIX_WORKER_NONCE").map_err(|_| {
                std::io::Error::new(
                    std::io::ErrorKind::PermissionDenied,
                    "UI worker is missing its broker nonce",
                )
            })?;
            phenoix_win32::broker::authenticate_ui_worker(&nonce)?;
            run_ui()?;
            return Ok(());
        }

        phenoix_win32::broker::run_broker()?;
        return Ok(());
    }

    #[cfg(not(windows))]
    {
        let _ = args;
        run_ui()?;
        Ok(())
    }
}

fn phenoix_window_icon() -> std::sync::Arc<egui::IconData> {
    let decoded = image::load_from_memory(include_bytes!(
        "../../../assets/brand/phoenix-mark.png"
    ))
    .expect("embedded phoenix icon must be a valid PNG");
    let rgba = decoded.to_rgba8();
    std::sync::Arc::new(egui::IconData {
        rgba: rgba.into_raw(),
        width: 64,
        height: 64,
    })
}

fn run_ui() -> eframe::Result<()> {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Roblox Phenoix")
            .with_icon(phenoix_window_icon())
            .with_inner_size([1180.0, 780.0])
            .with_min_inner_size([900.0, 620.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Roblox Phenoix",
        options,
        Box::new(|_creation_context| Ok(Box::new(PhenoixApp::new()))),
    )
}

#[cfg(test)]
mod screenshot_vault_tests {
    use super::*;
    use std::{fs, path::PathBuf};

    struct TestDirectory(PathBuf);

    impl TestDirectory {
        fn new() -> Self {
            let path = std::env::temp_dir()
                .join(format!("phenoix-screenshot-test-{}", uuid::Uuid::now_v7()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TestDirectory {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn preview_loader_downscales_images_without_changing_the_source() {
        let temp = TestDirectory::new();
        let image_path = temp.0.join("preview.png");
        let source = image::RgbaImage::from_pixel(1440, 960, image::Rgba([40, 80, 120, 255]));
        source.save(&image_path).unwrap();
        let original_bytes = fs::read(&image_path).unwrap();

        let (canonical_path, preview) = load_screenshot_preview(&image_path, &temp.0).unwrap();

        assert_eq!(canonical_path, fs::canonicalize(&image_path).unwrap());
        assert_eq!(preview.size, [720, 480]);
        assert_eq!(fs::read(&image_path).unwrap(), original_bytes);
    }

    #[test]
    fn preview_loader_rejects_images_outside_the_selected_folder() {
        let selected = TestDirectory::new();
        let external = TestDirectory::new();
        let image_path = external.0.join("outside.png");
        image::RgbaImage::from_pixel(8, 8, image::Rgba([255, 0, 0, 255]))
            .save(&image_path)
            .unwrap();

        let error = load_screenshot_preview(&image_path, &selected.0).unwrap_err();

        assert!(error.contains("outside the selected folder"));
    }

    #[test]
    fn preview_loader_rejects_images_above_the_dimension_limit() {
        let temp = TestDirectory::new();
        let image_path = temp.0.join("too-wide.png");
        image::RgbaImage::from_pixel(4097, 1, image::Rgba([255, 0, 0, 255]))
            .save(&image_path)
            .unwrap();

        assert!(load_screenshot_preview(&image_path, &temp.0).is_err());
    }

    #[test]
    fn recursively_indexes_supported_images_without_reading_other_files() {
        let temp = TestDirectory::new();
        let nested = temp.0.join("2026").join("December");
        fs::create_dir_all(&nested).unwrap();
        fs::write(temp.0.join("root.png"), []).unwrap();
        fs::write(nested.join("nested.webp"), []).unwrap();
        fs::write(nested.join("notes.txt"), b"not an image").unwrap();

        let (entries, truncated) = scan_screenshot_directory(&temp.0).unwrap();

        assert!(!truncated);
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().any(|entry| entry.name == "root.png"));
        assert!(entries.iter().any(|entry| entry.name == "nested.webp"));
        let canonical_root = fs::canonicalize(&temp.0).unwrap();
        assert!(
            entries
                .iter()
                .all(|entry| entry.path.starts_with(&canonical_root))
        );
    }

    #[test]
    fn recursive_scan_stops_at_the_five_hundred_file_cap() {
        let temp = TestDirectory::new();
        for index in 0..(MAX_SCREENSHOT_FILES + 3) {
            fs::write(temp.0.join(format!("image-{index:04}.png")), []).unwrap();
        }

        let (entries, truncated) = scan_screenshot_directory(&temp.0).unwrap();

        assert_eq!(entries.len(), MAX_SCREENSHOT_FILES);
        assert!(truncated);
    }

    #[test]
    fn recursive_scan_never_follows_symlinks_outside_the_selected_root() {
        let temp = TestDirectory::new();
        let external = TestDirectory::new();
        fs::write(external.0.join("outside.png"), []).unwrap();

        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&external.0, temp.0.join("external")).unwrap();
            let (entries, _) = scan_screenshot_directory(&temp.0).unwrap();
            assert!(entries.is_empty());
        }

        #[cfg(windows)]
        {
            use std::os::windows::fs::symlink_dir;
            if symlink_dir(&external.0, temp.0.join("external")).is_ok() {
                let (entries, _) = scan_screenshot_directory(&temp.0).unwrap();
                assert!(entries.is_empty());
            }
        }
    }

    #[test]
    fn recursive_scan_does_not_descend_beyond_the_depth_limit() {
        let temp = TestDirectory::new();
        let mut nested = temp.0.clone();
        for level in 0..=MAX_SCREENSHOT_DEPTH {
            nested = nested.join(format!("level-{level}"));
            fs::create_dir_all(&nested).unwrap();
        }
        fs::write(nested.join("too-deep.png"), []).unwrap();

        let (entries, truncated) = scan_screenshot_directory(&temp.0).unwrap();

        assert!(entries.is_empty());
        assert!(truncated);
    }
}
