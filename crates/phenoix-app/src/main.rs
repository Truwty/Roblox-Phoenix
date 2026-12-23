#![cfg_attr(windows, windows_subsystem = "windows")]
#![forbid(unsafe_code)]

use base64::{Engine as _, engine::general_purpose::URL_SAFE_NO_PAD};
use eframe::egui::{self, Align, Color32, Layout, RichText, Stroke, TextEdit};
use phenoix_accounts::{
    AccountStore, CommunityBookmarkStore, ConfigProfileStore, ConfigScope, LaunchProfileStore,
};
use phenoix_core::{AccountProfile, AuthState};
use phenoix_diag::export::{ExportText, build_redacted_zip};
#[cfg(windows)]
use phenoix_ipc::BrokerCommand;
use phenoix_launch::recover_incomplete_transactions;
#[cfg(windows)]
use std::collections::VecDeque;
use std::collections::{HashMap, HashSet};
use std::{
    fs,
    path::{Path, PathBuf},
    process::Command,
    sync::mpsc::{self, Receiver, Sender, TryRecvError},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use tracing_subscriber::EnvFilter;

mod navigation;
mod roblox_catalog;
mod roblox_oauth;
mod ui;

use navigation::Section;
#[cfg(windows)]
use ui::sparkline;
use ui::{empty_panel, format_bytes, format_duration, info_tile, metric_card, primary_button};

#[derive(Debug, Clone)]
struct ScreenshotEntry {
    path: PathBuf,
    name: String,
    size_bytes: u64,
    modified_unix: u64,
}

#[derive(Debug)]
enum CatalogWorkerMessage {
    Discovered(Result<roblox_catalog::CatalogDiscovery, String>),
    SortContent {
        sort_id: String,
        append: bool,
        result: Result<roblox_catalog::CatalogSortPage, String>,
    },
    Searched {
        query: String,
        append: bool,
        result: Result<roblox_catalog::CatalogSearchPage, String>,
    },
    GameImages(Vec<roblox_catalog::CatalogImage>),
    SavedPlaceImages(Vec<roblox_catalog::CatalogImage>),
}

#[cfg(windows)]
#[derive(Debug, Clone)]
struct MonitorRow {
    metrics: phenoix_win32::process::ProcessMetrics,
    cpu_percent: Option<f32>,
    cpu_history: Vec<f32>,
}

const MAX_SCREENSHOT_DEPTH: usize = 5;
const MAX_SCREENSHOT_DIRECTORIES: usize = 1_000;
const MAX_SCREENSHOT_ENTRIES: usize = 10_000;
const MAX_SCREENSHOT_FILES: usize = 500;

const CONFIG_SHARE_CODE_PREFIX: &str = "PHOINEXCFG1:";
const DEFAULT_ROBLOX_OAUTH_CLIENT_ID: &str = "7320018700591496828";
const MAX_CONFIG_SHARE_BYTES: usize = 64 * 1024;
fn encode_config_share_code(
    feature_id: &str,
    config: &serde_json::Value,
) -> Result<String, String> {
    let feature_id = feature_id.trim();
    if phenoix_mods::schemas::default_config(feature_id).is_err() || !config.is_object() {
        return Err("Choose a known feature and provide a JSON object.".to_owned());
    }
    let payload = serde_json::json!({"format":"phoinex-feature-config","version":1,"feature_id":feature_id,"config":config});
    let bytes = serde_json::to_vec(&payload).map_err(|e| e.to_string())?;
    if bytes.len() > MAX_CONFIG_SHARE_BYTES {
        return Err("The share code exceeds the 64 KiB data limit.".to_owned());
    }
    Ok(format!(
        "{CONFIG_SHARE_CODE_PREFIX}{}",
        URL_SAFE_NO_PAD.encode(bytes)
    ))
}
fn decode_config_share_code(code: &str) -> Result<(String, serde_json::Value), String> {
    let encoded = code
        .trim()
        .strip_prefix(CONFIG_SHARE_CODE_PREFIX)
        .ok_or_else(|| "This is not a Phoinex feature configuration share code.".to_owned())?;
    if encoded.is_empty() || encoded.len() > 90 * 1024 {
        return Err("The share code is empty or exceeds the import limit.".to_owned());
    }
    let bytes = URL_SAFE_NO_PAD
        .decode(encoded)
        .map_err(|_| "The share code is not valid base64url data.".to_owned())?;
    if bytes.len() > MAX_CONFIG_SHARE_BYTES {
        return Err("The decoded share code exceeds 64 KiB.".to_owned());
    }
    let payload: serde_json::Value = serde_json::from_slice(&bytes)
        .map_err(|_| "The share code contains invalid JSON.".to_owned())?;
    let object = payload
        .as_object()
        .ok_or_else(|| "The share code must contain a JSON object.".to_owned())?;
    if object.len() != 4
        || object.get("format").and_then(serde_json::Value::as_str)
            != Some("phoinex-feature-config")
        || object.get("version").and_then(serde_json::Value::as_u64) != Some(1)
    {
        return Err("The share code format or version is not supported.".to_owned());
    }
    let feature_id = object
        .get("feature_id")
        .and_then(serde_json::Value::as_str)
        .ok_or_else(|| "The share code has no feature ID.".to_owned())?;
    if phenoix_mods::schemas::default_config(feature_id).is_err() {
        return Err("The share code refers to an unknown feature.".to_owned());
    }
    let config = object
        .get("config")
        .cloned()
        .filter(serde_json::Value::is_object)
        .ok_or_else(|| "Shared feature configuration must be a JSON object.".to_owned())?;
    Ok((feature_id.to_owned(), config))
}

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

struct PhoinexApp {
    section: Section,
    search_query: String,
    nav_expanded: bool,
    quick_actions_open: bool,
    selected_game_id: Option<uuid::Uuid>,
    brand_texture: Option<egui::TextureHandle>,
    data_dir: PathBuf,
    accounts: Option<AccountStore>,
    storage_error: Option<String>,
    username: String,
    display_name: String,
    user_id: String,
    roblox_oauth_client_id: String,
    oauth_sender: Sender<Result<roblox_oauth::RobloxIdentity, String>>,
    oauth_receiver: Receiver<Result<roblox_oauth::RobloxIdentity, String>>,
    oauth_login_pending: bool,
    place_id: String,
    screenshot_dir: String,
    status: String,
    status_is_error: bool,
    toast_at: Option<Instant>,
    last_export: Option<PathBuf>,
    network_results: Option<Vec<phenoix_mods::network::EndpointProbe>>,
    network_receiver: Option<Receiver<Vec<phenoix_mods::network::EndpointProbe>>>,
    catalog_sender: Sender<CatalogWorkerMessage>,
    catalog_receiver: Receiver<CatalogWorkerMessage>,
    catalog_sorts: Vec<roblox_catalog::CatalogSort>,
    catalog_games: Vec<roblox_catalog::CatalogGame>,
    catalog_query: String,
    catalog_session_id: Option<String>,
    catalog_sort_session_id: Option<String>,
    catalog_next_page: Option<String>,
    catalog_selected_sort: usize,
    catalog_is_search: bool,
    catalog_loading: bool,
    catalog_requested: bool,
    catalog_error: Option<String>,
    catalog_images: HashMap<u64, egui::TextureHandle>,
    saved_game_images: HashMap<u64, egui::TextureHandle>,
    saved_icon_requested: HashSet<u64>,
    launch_profiles: Option<LaunchProfileStore>,
    launch_profile_error: Option<String>,
    launch_profile_name: String,
    launch_profile_place_id: String,
    community_bookmarks: Option<CommunityBookmarkStore>,
    community_bookmark_error: Option<String>,
    community_bookmark_name: String,
    community_bookmark_url: String,
    config_share_code: String,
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
    monitor_rows: Vec<MonitorRow>,
    #[cfg(windows)]
    process_cpu_samples: HashMap<u32, (Instant, u64)>,
    #[cfg(windows)]
    process_cpu_history: HashMap<u32, VecDeque<f32>>,
    #[cfg(windows)]
    monitor_error: Option<String>,
    #[cfg(windows)]
    last_process_refresh: Option<Instant>,
    #[cfg(windows)]
    hud_open: bool,
    #[cfg(windows)]
    mute_restore_volume: Option<u8>,
    #[cfg(windows)]
    presence_error: Option<String>,
}

impl PhoinexApp {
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
                "Ready. Link your Roblox identity with official OAuth.".to_owned(),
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
        let (community_bookmarks, community_bookmark_error) =
            match CommunityBookmarkStore::open(data_dir.join("community-bookmarks.json")) {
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

        let (catalog_sender, catalog_receiver) = mpsc::channel();
        let roblox_oauth_client_id =
            fs::read_to_string(data_dir.join("roblox-oauth-client-id.txt"))
                .ok()
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| DEFAULT_ROBLOX_OAUTH_CLIENT_ID.to_owned());
        let (oauth_sender, oauth_receiver) = mpsc::channel();

        Self {
            section: Section::Home,
            search_query: String::new(),
            nav_expanded: true,
            quick_actions_open: false,
            selected_game_id: None,
            brand_texture: None,
            data_dir,
            accounts,
            storage_error,
            username: String::new(),
            display_name: String::new(),
            user_id: String::new(),
            roblox_oauth_client_id,
            oauth_sender,
            oauth_receiver,
            oauth_login_pending: false,
            place_id: String::new(),
            screenshot_dir,
            status: startup_status,
            status_is_error: startup_status_is_error,
            toast_at: None,
            last_export: None,
            network_results: None,
            network_receiver: None,
            catalog_sender,
            catalog_receiver,
            catalog_sorts: Vec::new(),
            catalog_games: Vec::new(),
            catalog_query: String::new(),
            catalog_session_id: None,
            catalog_sort_session_id: None,
            catalog_next_page: None,
            catalog_selected_sort: 0,
            catalog_is_search: false,
            catalog_loading: false,
            catalog_requested: false,
            catalog_error: None,
            catalog_images: HashMap::new(),
            saved_game_images: HashMap::new(),
            saved_icon_requested: HashSet::new(),
            launch_profiles,
            launch_profile_error,
            launch_profile_name: String::new(),
            launch_profile_place_id: String::new(),
            community_bookmarks,
            community_bookmark_error,
            community_bookmark_name: String::new(),
            community_bookmark_url: String::new(),
            config_share_code: String::new(),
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
            monitor_rows: Vec::new(),
            #[cfg(windows)]
            process_cpu_samples: HashMap::new(),
            #[cfg(windows)]
            process_cpu_history: HashMap::new(),
            #[cfg(windows)]
            monitor_error: None,
            #[cfg(windows)]
            last_process_refresh: None,
            #[cfg(windows)]
            hud_open: false,
            #[cfg(windows)]
            mute_restore_volume: None,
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

    fn load_cached_catalog_images(&mut self, context: &egui::Context) {
        const MAX_CACHED_IMAGE_BYTES: u64 = 2 * 1024 * 1024;
        let cache_dir = self.data_dir.join("catalog-cache");
        let catalog_ids = self
            .catalog_games
            .iter()
            .map(|game| game.universe_id)
            .collect::<Vec<_>>();
        let place_ids = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default()
            .into_iter()
            .map(|profile| profile.place_id)
            .collect::<Vec<_>>();

        for (id, prefix, target) in catalog_ids
            .into_iter()
            .map(|id| (id, "universe", false))
            .chain(place_ids.into_iter().map(|id| (id, "place", true)))
        {
            let already_loaded = if target {
                self.saved_game_images.contains_key(&id)
            } else {
                self.catalog_images.contains_key(&id)
            };
            if already_loaded {
                continue;
            }

            let path = cache_dir.join(format!("{prefix}-{id}.png"));
            let Ok(metadata) = fs::metadata(&path) else {
                continue;
            };
            if !metadata.is_file() || metadata.len() == 0 || metadata.len() > MAX_CACHED_IMAGE_BYTES
            {
                continue;
            }
            let Ok(bytes) = fs::read(&path) else {
                continue;
            };
            let Ok(decoded) = image::load_from_memory(&bytes) else {
                continue;
            };
            let rgba = decoded.to_rgba8();
            let dimensions = [rgba.width() as usize, rgba.height() as usize];
            let color_image = egui::ColorImage::from_rgba_unmultiplied(dimensions, rgba.as_raw());
            let texture = context.load_texture(
                format!("roblox-{prefix}-icon-{id}"),
                color_image,
                egui::TextureOptions::LINEAR,
            );
            if target {
                self.saved_game_images.insert(id, texture);
            } else {
                self.catalog_images.insert(id, texture);
            }
        }
    }

    fn persist_catalog_image_cache(&self, prefix: &str, images: &[roblox_catalog::CatalogImage]) {
        const MAX_IMAGE_BYTES: usize = 2 * 1024 * 1024;
        const MAX_CACHE_BYTES: u64 = 16 * 1024 * 1024;

        let cache_dir = self.data_dir.join("catalog-cache");
        if fs::create_dir_all(&cache_dir).is_err() {
            return;
        }

        for image in images {
            if image.bytes.is_empty() || image.bytes.len() > MAX_IMAGE_BYTES {
                continue;
            }
            let path = cache_dir.join(format!("{prefix}-{}.png", image.target_id));
            let temporary = cache_dir.join(format!("{prefix}-{}.png.tmp", image.target_id));
            if fs::write(&temporary, &image.bytes).is_err() {
                continue;
            }
            let _ = fs::remove_file(&path);
            if fs::rename(&temporary, &path).is_err() {
                let _ = fs::remove_file(&temporary);
            }
        }

        let Ok(entries) = fs::read_dir(&cache_dir) else {
            return;
        };
        let mut cached_files = Vec::new();
        let mut total_bytes = 0u64;
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|extension| extension.to_str()) != Some("png") {
                continue;
            }
            let Ok(metadata) = fs::symlink_metadata(&path) else {
                continue;
            };
            if !metadata.is_file() || metadata.file_type().is_symlink() {
                continue;
            }
            let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
            total_bytes = total_bytes.saturating_add(metadata.len());
            cached_files.push((path, metadata.len(), modified));
        }

        if total_bytes <= MAX_CACHE_BYTES {
            return;
        }
        cached_files.sort_by_key(|(_, _, modified)| *modified);
        for (path, size, _) in cached_files {
            if total_bytes <= MAX_CACHE_BYTES {
                break;
            }
            if fs::remove_file(path).is_ok() {
                total_bytes = total_bytes.saturating_sub(size);
            }
        }
    }

    fn start_catalog_discovery(&mut self, context: egui::Context, force: bool) {
        if self.catalog_loading {
            return;
        }
        if !force && self.catalog_requested {
            return;
        }

        self.catalog_requested = true;
        self.catalog_loading = true;
        self.catalog_error = None;
        self.catalog_is_search = false;
        self.catalog_next_page = None;
        self.set_status("Fetching live games from Roblox Discover…", false);

        let sender = self.catalog_sender.clone();
        let result = std::thread::Builder::new()
            .name("phoinex-roblox-discover".to_owned())
            .spawn(move || {
                let discovery = roblox_catalog::discover_sorts();
                let first_sort = discovery
                    .as_ref()
                    .ok()
                    .and_then(|catalogue| catalogue.sorts.first())
                    .map(|sort| sort.sort_id.clone());
                let session_id = discovery
                    .as_ref()
                    .ok()
                    .map(|catalogue| catalogue.session_id.clone());

                let _ = sender.send(CatalogWorkerMessage::Discovered(discovery));
                context.request_repaint();

                if let (Some(sort_id), Some(session_id)) = (first_sort, session_id) {
                    let result =
                        roblox_catalog::get_sort_content(&sort_id, None, Some(&session_id));
                    let games = result
                        .as_ref()
                        .ok()
                        .map(|page| page.games.clone())
                        .unwrap_or_default();
                    let _ = sender.send(CatalogWorkerMessage::SortContent {
                        sort_id,
                        append: false,
                        result,
                    });
                    context.request_repaint();

                    if !games.is_empty() {
                        let images = roblox_catalog::download_game_icons(&games, 120);
                        let _ = sender.send(CatalogWorkerMessage::GameImages(images));
                        context.request_repaint();
                    }
                }
            });

        if let Err(error) = result {
            self.catalog_loading = false;
            self.catalog_error = Some(format!(
                "Could not start the Roblox catalogue worker: {error}"
            ));
        }
    }
    fn start_catalog_sort_content(
        &mut self,
        index: usize,
        page_token: Option<String>,
        append: bool,
        context: egui::Context,
    ) {
        let Some(sort) = self.catalog_sorts.get(index) else {
            self.catalog_error =
                Some("That Roblox Discover category is no longer available.".to_owned());
            return;
        };
        if self.catalog_loading {
            return;
        }

        let sort_id = sort.sort_id.clone();
        self.catalog_selected_sort = index;
        self.catalog_is_search = false;
        self.catalog_loading = true;
        self.catalog_error = None;
        if !append {
            self.catalog_next_page = None;
            self.catalog_games = sort.games.clone();
        }

        let session_id = self.catalog_sort_session_id.clone();
        let sender = self.catalog_sender.clone();
        let worker_sort_id = sort_id.clone();
        let result = std::thread::Builder::new()
            .name("phoinex-roblox-sort-content".to_owned())
            .spawn(move || {
                let result = roblox_catalog::get_sort_content(
                    &worker_sort_id,
                    page_token.as_deref(),
                    session_id.as_deref(),
                );
                let games = result
                    .as_ref()
                    .ok()
                    .map(|page| page.games.clone())
                    .unwrap_or_default();

                let _ = sender.send(CatalogWorkerMessage::SortContent {
                    sort_id: worker_sort_id,
                    append,
                    result,
                });
                context.request_repaint();

                if !games.is_empty() {
                    let images = roblox_catalog::download_game_icons(&games, 80);
                    let _ = sender.send(CatalogWorkerMessage::GameImages(images));
                    context.request_repaint();
                }
            });

        if let Err(error) = result {
            self.catalog_loading = false;
            self.catalog_error = Some(format!(
                "Could not start the Roblox category request: {error}"
            ));
        }
    }

    fn start_catalog_search(
        &mut self,
        page_token: Option<String>,
        append: bool,
        context: egui::Context,
    ) {
        let query = self.catalog_query.trim().to_owned();
        if query.is_empty() {
            self.catalog_error = Some("Enter a game name to search Roblox.".to_owned());
            return;
        }
        if self.catalog_loading {
            return;
        }

        self.catalog_loading = true;
        self.catalog_error = None;
        self.catalog_is_search = true;
        let session_id = if append {
            self.catalog_session_id.clone()
        } else {
            self.catalog_session_id = None;
            None
        };
        if !append {
            self.catalog_next_page = None;
            self.catalog_games.clear();
        }
        let sender = self.catalog_sender.clone();

        let result = std::thread::Builder::new()
            .name("phoinex-roblox-search".to_owned())
            .spawn(move || {
                let search = roblox_catalog::search_games(
                    &query,
                    page_token.as_deref(),
                    session_id.as_deref(),
                );
                let games = search
                    .as_ref()
                    .ok()
                    .map(|page| page.games.clone())
                    .unwrap_or_default();

                let _ = sender.send(CatalogWorkerMessage::Searched {
                    query,
                    append,
                    result: search,
                });
                context.request_repaint();

                if !games.is_empty() {
                    let images = roblox_catalog::download_game_icons(&games, 50);
                    let _ = sender.send(CatalogWorkerMessage::GameImages(images));
                    context.request_repaint();
                }
            });

        if let Err(error) = result {
            self.catalog_loading = false;
            self.catalog_error = Some(format!("Could not start Roblox search: {error}"));
        }
    }

    fn start_saved_place_images(&mut self, place_ids: Vec<u64>, context: egui::Context) {
        let missing = place_ids
            .into_iter()
            .filter(|id| {
                !self.saved_game_images.contains_key(id) && self.saved_icon_requested.insert(*id)
            })
            .collect::<Vec<_>>();
        if missing.is_empty() {
            return;
        }

        let sender = self.catalog_sender.clone();
        let _ = std::thread::Builder::new()
            .name("phoinex-roblox-saved-icons".to_owned())
            .spawn(move || {
                let images = roblox_catalog::download_place_icons(&missing, missing.len());
                let _ = sender.send(CatalogWorkerMessage::SavedPlaceImages(images));
                context.request_repaint();
            });
    }

    fn collect_catalog_messages(&mut self, context: &egui::Context) {
        loop {
            match self.catalog_receiver.try_recv() {
                Ok(CatalogWorkerMessage::Discovered(result)) => {
                    self.catalog_loading = false;
                    match result {
                        Ok(sorts) => {
                            self.catalog_error = None;
                            self.catalog_sorts = sorts.sorts;
                            self.catalog_sort_session_id = Some(sorts.session_id);
                            if !self.catalog_is_search {
                                self.catalog_selected_sort = 0;
                                self.catalog_games = self
                                    .catalog_sorts
                                    .first()
                                    .map(|sort| sort.games.clone())
                                    .unwrap_or_default();
                                self.catalog_next_page = None;
                            }
                            self.set_status("Roblox Discover categories loaded.", false);
                        }
                        Err(error) => {
                            self.catalog_error = Some(error);
                            self.set_status("Roblox Discover could not be loaded.", true);
                        }
                    }
                }
                Ok(CatalogWorkerMessage::SortContent {
                    sort_id,
                    append,
                    result,
                }) => {
                    let selected_sort_matches = self
                        .catalog_sorts
                        .get(self.catalog_selected_sort)
                        .is_some_and(|sort| sort.sort_id == sort_id);
                    if !selected_sort_matches || self.catalog_is_search {
                        continue;
                    }
                    match result {
                        Ok(page) => {
                            self.catalog_sort_session_id = Some(page.session_id.clone());
                            if append {
                                for game in page.games {
                                    if !self
                                        .catalog_games
                                        .iter()
                                        .any(|existing| existing.universe_id == game.universe_id)
                                    {
                                        self.catalog_games.push(game);
                                    }
                                }
                            } else {
                                self.catalog_games = page.games;
                            }
                            self.catalog_next_page = page.next_page_token;
                            self.catalog_error = None;
                            self.catalog_loading = false;
                            self.set_status("Roblox Discover category loaded.", false);
                        }
                        Err(error) => {
                            self.catalog_loading = false;
                            self.catalog_error = Some(error);
                            self.set_status("Roblox category could not be loaded.", true);
                        }
                    }
                }
                Ok(CatalogWorkerMessage::Searched {
                    query: _,
                    append,
                    result,
                }) => match result {
                    Ok(page) => {
                        self.catalog_session_id = Some(page.session_id.clone());
                        if append {
                            for game in page.games {
                                if !self
                                    .catalog_games
                                    .iter()
                                    .any(|existing| existing.universe_id == game.universe_id)
                                {
                                    self.catalog_games.push(game);
                                }
                            }
                        } else {
                            self.catalog_games = page.games;
                        }
                        self.catalog_next_page = page.next_page_token;
                        self.catalog_error = None;
                        self.catalog_loading = false;
                        self.set_status("Roblox game search completed.", false);
                    }
                    Err(error) => {
                        self.catalog_loading = false;
                        self.catalog_error = Some(error);
                        self.set_status("Roblox game search failed.", true);
                    }
                },
                Ok(CatalogWorkerMessage::GameImages(images)) => {
                    self.persist_catalog_image_cache("universe", &images);
                    for image in images {
                        if let Ok(decoded) = image::load_from_memory(&image.bytes) {
                            let rgba = decoded.to_rgba8();
                            let dimensions = [rgba.width() as usize, rgba.height() as usize];
                            let color_image =
                                egui::ColorImage::from_rgba_unmultiplied(dimensions, rgba.as_raw());
                            let texture = context.load_texture(
                                format!("roblox-game-icon-{}", image.target_id),
                                color_image,
                                egui::TextureOptions::LINEAR,
                            );
                            self.catalog_images.insert(image.target_id, texture);
                        }
                    }
                }
                Ok(CatalogWorkerMessage::SavedPlaceImages(images)) => {
                    self.persist_catalog_image_cache("place", &images);
                    for image in images {
                        if let Ok(decoded) = image::load_from_memory(&image.bytes) {
                            let rgba = decoded.to_rgba8();
                            let dimensions = [rgba.width() as usize, rgba.height() as usize];
                            let color_image =
                                egui::ColorImage::from_rgba_unmultiplied(dimensions, rgba.as_raw());
                            let texture = context.load_texture(
                                format!("roblox-saved-place-icon-{}", image.target_id),
                                color_image,
                                egui::TextureOptions::LINEAR,
                            );
                            self.saved_game_images.insert(image.target_id, texture);
                        }
                    }
                }
                Err(TryRecvError::Empty) | Err(TryRecvError::Disconnected) => break,
            }
        }
    }

    fn save_catalog_game(&mut self, game: &roblox_catalog::CatalogGame) {
        let Some(store) = self.launch_profiles.as_mut() else {
            self.set_status("Saved experience storage is unavailable.", true);
            return;
        };
        match store.add_profile(&game.name, game.root_place_id) {
            Ok(_) => {
                self.saved_icon_requested.remove(&game.root_place_id);
                self.set_status(format!("Saved {} to your library.", game.name), false);
            }
            Err(error) => self.set_status(error.to_string(), true),
        }
    }

    fn set_status(&mut self, message: impl Into<String>, is_error: bool) {
        self.status = message.into();
        self.status_is_error = is_error;
        self.toast_at = Some(Instant::now());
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

    fn save_roblox_oauth_client_id(&mut self) {
        let client_id = self.roblox_oauth_client_id.trim();
        if !roblox_oauth::validate_client_id(client_id) {
            self.set_status("Enter a valid numeric Roblox OAuth Client ID.", true);
            return;
        }
        match fs::write(self.data_dir.join("roblox-oauth-client-id.txt"), client_id) {
            Ok(()) => {
                self.roblox_oauth_client_id = client_id.to_owned();
                self.set_status("Roblox OAuth Client ID saved on this PC.", false);
            }
            Err(_) => self.set_status("Could not save the Roblox OAuth Client ID.", true),
        }
    }

    fn start_roblox_login(&mut self) {
        let client_id = self.roblox_oauth_client_id.trim().to_owned();
        match roblox_oauth::begin_login(client_id, self.oauth_sender.clone()) {
            Ok(()) => {
                self.oauth_login_pending = true;
                self.set_status("Opening the official Roblox sign-in page…", false);
            }
            Err(error) => self.set_status(error, true),
        }
    }

    fn refresh_roblox_link(&mut self, user_id: u64) {
        let client_id = self.roblox_oauth_client_id.trim().to_owned();
        if !roblox_oauth::validate_client_id(&client_id) {
            self.set_status(
                "Save the Roblox OAuth Client ID before refreshing links.",
                true,
            );
            return;
        }
        let refresh_token = match roblox_oauth::load_refresh_token(&self.data_dir, user_id) {
            Ok(token) => token,
            Err(error) => {
                self.set_status(error, true);
                return;
            }
        };
        match roblox_oauth::begin_refresh(
            client_id,
            self.data_dir.clone(),
            user_id,
            refresh_token,
            self.oauth_sender.clone(),
        ) {
            Ok(()) => {
                self.oauth_login_pending = true;
                self.set_status("Checking the saved Roblox account link…", false);
            }
            Err(error) => self.set_status(error, true),
        }
    }

    fn collect_roblox_oauth_result(&mut self) {
        let result = match self.oauth_receiver.try_recv() {
            Ok(result) => result,
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => return,
        };
        self.oauth_login_pending = false;
        match result {
            Err(error) => self.set_status(error, true),
            Ok(identity) => {
                let user_id = identity.user_id;
                let username = identity.username.clone();
                if let Err(error) = roblox_oauth::store_refresh_token(
                    &self.data_dir,
                    user_id,
                    &identity.refresh_token,
                ) {
                    self.set_status(error, true);
                    return;
                }
                let link_result = self.accounts.as_mut().ok_or_else(|| {
                    "Account storage is unavailable. Your sign-in was not saved.".to_owned()
                }).and_then(|store| {
                    store.link_verified_profile(
                        &identity.username,
                        &identity.display_name,
                        identity.user_id,
                    ).map_err(|error| format!("Roblox sign-in succeeded, but the account could not be saved: {error}"))
                });
                match link_result {
                    Ok(_) => self.set_status(
                        format!("Roblox account @{username} is now linked to Phoinex."),
                        false,
                    ),
                    Err(error) => self.set_status(error, true),
                }
            }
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
        let user_id = self
            .accounts
            .as_ref()
            .and_then(|store| store.get(id))
            .map(|profile| profile.user_id);
        if let Some(user_id) = user_id {
            if let Err(error) = roblox_oauth::delete_refresh_token(&self.data_dir, user_id) {
                self.set_status(error, true);
                return;
            }
        }
        match self.accounts.as_mut().map(|store| store.remove(id)) {
            Some(Ok(_)) => self.set_status(
                "Account profile and saved OAuth link removed from this device.",
                false,
            ),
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
                format!("Could not contact the Phoinex broker: {error}"),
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

    fn add_community_bookmark(&mut self) {
        let result = self
            .community_bookmarks
            .as_mut()
            .map(|s| s.add(&self.community_bookmark_name, &self.community_bookmark_url));
        match result {
            Some(Ok(_)) => {
                self.community_bookmark_name.clear();
                self.community_bookmark_url.clear();
                self.community_bookmark_error = None;
                self.set_status("Community bookmark saved.", false);
            }
            Some(Err(e)) => {
                self.community_bookmark_error = Some(e.to_string());
                self.set_status(e.to_string(), true);
            }
            None => {
                self.community_bookmark_error =
                    Some("Community bookmark storage is unavailable.".to_owned());
            }
        }
    }
    fn remove_community_bookmark(&mut self, id: uuid::Uuid) {
        match self.community_bookmarks.as_mut().map(|s| s.remove(id)) {
            Some(Ok(_)) => {
                self.community_bookmark_error = None;
                self.set_status("Community bookmark removed.", false);
            }
            Some(Err(e)) => {
                self.community_bookmark_error = Some(e.to_string());
                self.set_status(e.to_string(), true);
            }
            None => {
                self.community_bookmark_error =
                    Some("Community bookmark storage is unavailable.".to_owned());
            }
        }
    }
    fn generate_config_share_code(&mut self) {
        let value = match serde_json::from_str::<serde_json::Value>(&self.config_json) {
            Ok(v) if v.is_object() => v,
            Ok(_) => {
                self.config_error = Some("The configuration must be a JSON object.".to_owned());
                return;
            }
            Err(e) => {
                self.config_error = Some(format!("Invalid JSON: {e}"));
                return;
            }
        };
        match encode_config_share_code(&self.config_feature_id, &value) {
            Ok(code) => {
                self.config_share_code = code;
                self.config_error = None;
                self.set_status("Share code generated. Only this feature's JSON is included; account identifiers are excluded.",false);
            }
            Err(e) => self.config_error = Some(e),
        }
    }
    fn load_config_share_code(&mut self) {
        match decode_config_share_code(&self.config_share_code) {
            Ok((feature_id, value)) => {
                self.config_feature_id = feature_id;
                self.config_json =
                    serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{}".to_owned());
                self.config_preview = None;
                self.config_error = None;
                self.set_status("Share code loaded into the editor. Save the layer to apply it through schema validation.",false);
            }
            Err(e) => self.config_error = Some(e),
        }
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
        if self.status_is_error {
            return;
        }
        self.launch_place();
        if !self.status_is_error {
            if let Some(store) = self.launch_profiles.as_mut() {
                if let Err(error) = store.mark_launched(id) {
                    self.set_status(
                        format!(
                            "Experience launched, but recent history could not be saved: {error}"
                        ),
                        true,
                    );
                }
            }
        }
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
            "Roblox Phoinex diagnostics\nVersion: {}\nOS: {}\nArchitecture: {}\nTimestamp (UTC): {}\nLocal profile count: {}\nLocal profile selected: {}\nAccount identifiers: Not collected\nData directory: [REDACTED]\nRoblox credentials: Not collected\nProcess memory: Not collected\n",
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

    #[cfg(windows)]
    fn refresh_process_metrics(&mut self) {
        use std::collections::HashSet;

        if self
            .last_process_refresh
            .is_some_and(|last| last.elapsed() < Duration::from_millis(850))
        {
            return;
        }
        self.last_process_refresh = Some(Instant::now());

        match phenoix_win32::process::read_running_roblox_metrics() {
            Ok(metrics) => {
                let now = Instant::now();
                let mut active_processes = HashSet::new();
                let mut rows = Vec::with_capacity(metrics.len());

                for metric in metrics {
                    active_processes.insert(metric.process_id);
                    let cpu_percent = self.process_cpu_samples.get(&metric.process_id).and_then(
                        |(previous_time, previous_cpu)| {
                            let elapsed = now.duration_since(*previous_time).as_secs_f64();
                            if elapsed <= 0.001 {
                                None
                            } else {
                                let delta = metric.cpu_time_100ns.saturating_sub(*previous_cpu);
                                Some((delta as f64 / 10_000_000.0 / elapsed * 100.0) as f32)
                            }
                        },
                    );
                    self.process_cpu_samples
                        .insert(metric.process_id, (now, metric.cpu_time_100ns));

                    let history = self
                        .process_cpu_history
                        .entry(metric.process_id)
                        .or_default();
                    if let Some(value) = cpu_percent {
                        history.push_back(value.clamp(0.0, 100.0));
                        while history.len() > 28 {
                            history.pop_front();
                        }
                    }

                    rows.push(MonitorRow {
                        metrics: metric,
                        cpu_percent,
                        cpu_history: history.iter().copied().collect(),
                    });
                }

                self.process_cpu_samples
                    .retain(|process_id, _| active_processes.contains(process_id));
                self.process_cpu_history
                    .retain(|process_id, _| active_processes.contains(process_id));
                self.monitor_rows = rows;
                self.monitor_error = None;
            }
            Err(phenoix_win32::process::PriorityError::NoRunningClient) => {
                self.monitor_rows.clear();
                self.process_cpu_samples.clear();
                self.process_cpu_history.clear();
                self.monitor_error =
                    Some("No verified official Roblox Player process is running.".to_owned());
            }
            Err(error) => {
                self.monitor_error = Some(format!("Process telemetry is unavailable: {error}"));
            }
        }
    }

    #[cfg(windows)]
    fn focus_roblox(&mut self) {
        match phenoix_win32::process::focus_running_roblox() {
            Ok(()) => self.set_status(
                "Requested Windows focus for the verified Roblox Player window.",
                false,
            ),
            Err(error) => self.set_status(format!("Could not focus Roblox: {error}"), true),
        }
    }

    #[cfg(windows)]
    fn toggle_roblox_mute(&mut self) {
        match phenoix_win32::audio::read_roblox_volume_percent() {
            Ok(current) if current > 0 => {
                match phenoix_win32::audio::set_roblox_volume_percent(0) {
                    Ok(_) => {
                        self.mute_restore_volume = Some(current);
                        self.audio_volume_percent = 0.0;
                        self.set_status("Muted the Roblox Player audio session only.", false);
                    }
                    Err(error) => {
                        self.set_status(format!("Could not mute Roblox audio: {error}"), true)
                    }
                }
            }
            Ok(_) => {
                let restore = self.mute_restore_volume.take().unwrap_or(100);
                match phenoix_win32::audio::set_roblox_volume_percent(restore) {
                    Ok(_) => {
                        self.audio_volume_percent = f32::from(restore);
                        self.set_status(format!("Restored Roblox Player audio to {restore}%. Other applications were not changed."), false);
                    }
                    Err(error) => {
                        self.set_status(format!("Could not restore Roblox audio: {error}"), true)
                    }
                }
            }
            Err(error) => self.set_status(
                format!("Could not read the Roblox audio session: {error}"),
                true,
            ),
        }
    }

    #[cfg(windows)]
    fn render_process_monitor(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Roblox Player monitor").size(24.0).strong());
        ui.label(RichText::new("Read-only metrics for the verified official Windows Player process. Phoinex never reads process memory or changes game code.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if primary_button(ui, "Focus Roblox") {
                self.focus_roblox();
            }
            if ui.button("Mute / restore audio").clicked() {
                self.toggle_roblox_mute();
            }
            if ui
                .button(if self.hud_open {
                    "HUD is open"
                } else {
                    "Open second-screen HUD"
                })
                .clicked()
            {
                self.hud_open = true;
            }
            if ui.button("Refresh now").clicked() {
                self.last_process_refresh = None;
                self.refresh_process_metrics();
            }
        });
        ui.add_space(12.0);

        if let Some(error) = &self.monitor_error {
            empty_panel(ui, "Roblox Player not detected", error);
        } else if self.monitor_rows.is_empty() {
            empty_panel(
                ui,
                "Waiting for telemetry",
                "Start the official Roblox Player to see process metrics here.",
            );
        }

        for row in self.monitor_rows.clone() {
            egui::Frame::new()
                .fill(Color32::from_rgb(24, 20, 18))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                .corner_radius(egui::CornerRadius::same(8))
                .inner_margin(16.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("ROBLOX PLAYER")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            let (label, color) = if row.metrics.is_foreground {
                                ("FOREGROUND", Color32::from_rgb(133, 176, 137))
                            } else {
                                ("RUNNING", Color32::from_rgb(169, 151, 132))
                            };
                            ui.label(RichText::new(label).small().strong().color(color));
                        });
                    });
                    ui.label(
                        RichText::new(format!("PID {}", row.metrics.process_id))
                            .small()
                            .monospace()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                    ui.add_space(8.0);
                    ui.horizontal_wrapped(|ui| {
                        metric_card(
                            ui,
                            "CPU · ONE CORE",
                            &row.cpu_percent
                                .map(|value| format!("{value:.1}%"))
                                .unwrap_or_else(|| "—".to_owned()),
                            "Process CPU time delta",
                        );
                        metric_card(
                            ui,
                            "WORKING SET",
                            &format_bytes(row.metrics.working_set_bytes),
                            "Resident memory",
                        );
                        metric_card(
                            ui,
                            "UPTIME",
                            &format_duration(row.metrics.uptime_seconds),
                            "Since process start",
                        );
                    });
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new(format!("CPU history  {}", sparkline(&row.cpu_history)))
                            .monospace()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    ui.label(
                        RichText::new(format!(
                            "Private bytes · {}",
                            format_bytes(row.metrics.private_bytes)
                        ))
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                    );
                });
            ui.add_space(8.0);
        }

        ui.add_space(8.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("METRICS THAT ARE NOT AVAILABLE").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label("FPS / frame time  —  not available; no reliable, non-invasive Roblox frame telemetry provider is enabled.");
                ui.label("Game server ping  —  not available; the Network Helper checks fixed public HTTPS endpoints and is not an in-game ping.");
                ui.label("AFK state  —  not inferred. Phoinex does not watch player input or activity.");
                if ui.button("Open feature library / connectivity tools").clicked() {
                    self.section = Section::Modules;
                }
            });
    }

    #[cfg(windows)]
    fn render_monitor_hud(&mut self, context: &egui::Context) {
        if !self.hud_open {
            return;
        }

        let title = "Phoinex · Live HUD";
        let viewport = egui::ViewportId::from_hash_of("phoinex-live-hud");
        let rows = self.monitor_rows.clone();
        let account = self
            .active_profile()
            .map(|profile| profile.display_name)
            .unwrap_or_else(|| "No local profile".to_owned());
        let mut close_requested = false;

        context.show_viewport_immediate(
            viewport,
            egui::ViewportBuilder::default()
                .with_title(title)
                .with_inner_size([340.0, 250.0])
                .with_min_inner_size([300.0, 210.0])
                .with_resizable(true),
            |hud, _class| {
                hud.ctx().set_visuals(egui::Visuals::dark());
                if hud.input(|input| input.viewport().close_requested()) {
                    close_requested = true;
                }
                egui::CentralPanel::default()
                    .frame(
                        egui::Frame::new()
                            .fill(Color32::from_rgb(15, 13, 12))
                            .inner_margin(14.0),
                    )
                    .show(hud, |hud| {
                        hud.horizontal(|hud| {
                            hud.label(
                                RichText::new("✦ PHOINEX")
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            hud.with_layout(egui::Layout::right_to_left(Align::Center), |hud| {
                                hud.label(
                                    RichText::new("LIVE")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(133, 176, 137)),
                                );
                            });
                        });
                        hud.separator();
                        hud.label(
                            RichText::new(account.clone())
                                .strong()
                                .color(Color32::from_rgb(245, 239, 230)),
                        );
                        if let Some(row) = rows.first() {
                            hud.horizontal_wrapped(|hud| {
                                hud.label(
                                    RichText::new(format!(
                                        "CPU {}",
                                        row.cpu_percent
                                            .map(|v| format!("{v:.1}%"))
                                            .unwrap_or_else(|| "—".to_owned())
                                    ))
                                    .monospace(),
                                );
                                hud.label(
                                    RichText::new(format!(
                                        "RAM {}",
                                        format_bytes(row.metrics.working_set_bytes)
                                    ))
                                    .monospace(),
                                );
                            });
                            hud.label(
                                RichText::new(format!(
                                    "UPTIME {}",
                                    format_duration(row.metrics.uptime_seconds)
                                ))
                                .monospace()
                                .color(Color32::from_rgb(169, 151, 132)),
                            );
                            hud.label(
                                RichText::new(if row.metrics.is_foreground {
                                    "WINDOW · FOREGROUND"
                                } else {
                                    "WINDOW · BACKGROUND"
                                })
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                            );
                            hud.label(
                                RichText::new(sparkline(&row.cpu_history))
                                    .monospace()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                        } else {
                            hud.label("Roblox Player not detected.");
                        }
                        hud.separator();
                        hud.label(
                            RichText::new("FPS —     GAME PING —     AFK —")
                                .small()
                                .monospace()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        if hud.button("Close HUD").clicked() {
                            close_requested = true;
                        }
                    });
            },
        );

        if close_requested {
            self.hud_open = false;
        }
    }

    fn render_communities(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Community spaces").size(24.0).strong());
        ui.label(RichText::new("Official Phoinex support destinations. These links open externally; the launcher does not read messages, track members or automate social activity.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("DISCORD SUPPORT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(5.0);
                ui.label(
                    RichText::new("Announcements, help and community discussion.")
                        .color(Color32::from_rgb(245, 239, 230)),
                );
                ui.hyperlink_to(
                    "Join the Phoinex Discord support server",
                    "https://discord.gg/Qbgcjfk5S7",
                );
            });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("YAPIN SUPPORT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(5.0);
                ui.label(
                    RichText::new("A second support and community destination.")
                        .color(Color32::from_rgb(245, 239, 230)),
                );
                ui.hyperlink_to(
                    "Open the Phoinex Yapin server",
                    "https://yapin.gg/invite/SNZR",
                );
            });
        ui.add_space(14.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ROBLOX COMMUNITIES")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label("Browse and manage Roblox communities on Roblox itself.");
                ui.hyperlink_to(
                    "Open official Roblox Communities",
                    "https://www.roblox.com/communities",
                );
            });

        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("YOUR COMMUNITY BOOKMARKS")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label(
                    RichText::new(
                        "Save public Discord, Yapin or Roblox Communities links for quick access.",
                    )
                    .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label("Name");
                        ui.add_sized(
                            [210.0, 34.0],
                            TextEdit::singleline(&mut self.community_bookmark_name)
                                .hint_text("Community name"),
                        );
                    });
                    ui.vertical(|ui| {
                        ui.label("HTTPS invite / community URL");
                        ui.add_sized(
                            [400.0, 34.0],
                            TextEdit::singleline(&mut self.community_bookmark_url)
                                .hint_text("https://discord.gg/..."),
                        );
                    });
                    if primary_button(ui, "Add bookmark") {
                        self.add_community_bookmark();
                    }
                });
                ui.add_space(10.0);
                let items = self
                    .community_bookmarks
                    .as_ref()
                    .map(CommunityBookmarkStore::list)
                    .unwrap_or_default();
                if items.is_empty() {
                    ui.label(
                        RichText::new("No custom community bookmarks saved.")
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                }
                let mut remove_id = None;
                for item in items {
                    ui.horizontal(|ui| {
                        ui.hyperlink_to(&item.name, &item.url);
                        ui.label(
                            RichText::new(&item.url)
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        if ui.small_button("Remove").clicked() {
                            remove_id = Some(item.id);
                        }
                    });
                }
                if let Some(id) = remove_id {
                    self.remove_community_bookmark(id);
                }
            });
        if let Some(error) = &self.community_bookmark_error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
    }

    fn render_marketplace(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Marketplace").size(24.0).strong());
        ui.label(RichText::new("Use Roblox's official marketplace in your browser. Phoinex does not mirror catalogue discovery, scrape listings or handle trades.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ROBLOX AVATAR SHOP")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(6.0);
                ui.label("Browse avatar items and accessories on the official Roblox website.");
                ui.hyperlink_to("Open Roblox Marketplace", "https://www.roblox.com/catalog");
            });
        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("CREATOR STORE")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(6.0);
                ui.label("Creator assets and tools stay on Roblox's official destination.");
                ui.hyperlink_to(
                    "Open Roblox Creator Store",
                    "https://create.roblox.com/store",
                );
            });
    }

    fn render_chat(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Chat").size(24.0).strong());
        ui.label(RichText::new("Continue conversations through Roblox's official website or application. Phoinex does not read, send or automate messages.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(18.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(24, 20, 18))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(18.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ROBLOX MESSAGES")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.add_space(6.0);
                ui.label("Open the official Roblox messaging destination in your default browser.");
                ui.hyperlink_to("Open Roblox Messages", "https://www.roblox.com/messages");
            });
    }

    fn render_local_search(&mut self, ui: &mut egui::Ui, query: &str) {
        ui.label(RichText::new("Local search").size(22.0).strong());
        ui.label(RichText::new("Results are limited to your saved Phoinex data and built-in pages. Roblox catalogue, chat and global player searches are not queried.").small().color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(12.0);

        let accounts = self.profiles();
        let games = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let mut found = false;

        for profile in accounts {
            let haystack = format!(
                "{} {} {}",
                profile.display_name, profile.username, profile.user_id
            )
            .to_ascii_lowercase();
            if haystack.contains(query) {
                found = true;
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 20, 18))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&profile.display_name).strong());
                                ui.label(
                                    RichText::new(format!(
                                        "@{} · {}",
                                        profile.username, profile.user_id
                                    ))
                                    .small()
                                    .color(Color32::from_rgb(169, 151, 132)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if ui.button("Open Accounts").clicked() {
                                    self.section = Section::Accounts;
                                    self.search_query.clear();
                                }
                            });
                        });
                    });
            }
        }

        for game in games {
            let haystack = format!("{} {}", game.name, game.place_id).to_ascii_lowercase();
            if haystack.contains(query) {
                found = true;
                egui::Frame::new()
                    .fill(Color32::from_rgb(24, 20, 18))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                    .corner_radius(egui::CornerRadius::same(8))
                    .inner_margin(12.0)
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&game.name).strong());
                                ui.label(
                                    RichText::new(format!("Public place ID · {}", game.place_id))
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            });
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if primary_button(ui, "Launch") {
                                    self.launch_saved_profile(game.id);
                                    self.search_query.clear();
                                }
                                if ui.button("Open Games").clicked() {
                                    self.section = Section::Profiles;
                                    self.search_query.clear();
                                }
                            });
                        });
                    });
            }
        }

        for (section, label) in [
            (Section::Home, "Launchpad"),
            (Section::Profiles, "Games"),
            (Section::Accounts, "Accounts"),
            (Section::Communities, "Communities"),
            (Section::Marketplace, "Marketplace"),
            (Section::Chat, "Chat"),
            (Section::Monitor, "Process monitor"),
            (Section::Modules, "Feature library"),
            (Section::Configuration, "Feature configuration"),
            (Section::Screenshots, "Screenshot Vault"),
            (Section::Diagnostics, "Diagnostics"),
            (Section::Settings, "Settings"),
        ] {
            if label.to_ascii_lowercase().contains(query) {
                found = true;
                if ui.button(format!("Open {label}")).clicked() {
                    self.section = section;
                    self.search_query.clear();
                }
            }
        }

        if !found {
            empty_panel(
                ui,
                "No local matches",
                "Try a saved account label, saved experience name, place ID or Phoinex tool name.",
            );
        }
    }

    fn render_home(&mut self, ui: &mut egui::Ui) {
        let active = self.active_profile();
        let saved_games = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let local_profiles = self.profiles();
        let linked_count = local_profiles
            .iter()
            .filter(|profile| matches!(&profile.auth_state, AuthState::Linked { .. }))
            .count();
        let profile_count = linked_count.to_string();
        let game_count = saved_games.len().to_string();
        let hero_logo = self.brand_texture.clone();
        let discovery_context = ui.ctx().clone();
        self.start_catalog_discovery(discovery_context.clone(), false);
        self.load_cached_catalog_images(&discovery_context);
        self.start_saved_place_images(
            saved_games.iter().map(|game| game.place_id).collect(),
            ui.ctx().clone(),
        );

        let content_height = ui.available_height();
        let available_width = ui.available_width();
        let right_width = (available_width * 0.30).clamp(270.0, 320.0);
        let left_width = (available_width - right_width - 16.0).max(360.0);

        ui.horizontal(|ui| {
            ui.allocate_ui_with_layout(
                egui::vec2(left_width, content_height),
                egui::Layout::top_down(Align::Min),
                |main| {
                    main.set_min_width(left_width);
                    main.label(
                        RichText::new("WELCOME BACK")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    let welcome_name = active
                        .as_ref()
                        .map(|profile| profile.display_name.as_str())
                        .unwrap_or("Player");
                    main.label(
                        RichText::new(format!("{welcome_name}. Ready when you are."))
                            .size(25.0)
                            .strong()
                            .color(Color32::from_rgb(248, 241, 229)),
                    );
                    main.label(
                        RichText::new("Your Roblox setup, library and desktop tools — together.")
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                    main.add_space(14.0);

                    egui::Frame::new()
                        .fill(Color32::from_rgb(34, 19, 13))
                        .stroke(Stroke::new(1.2, Color32::from_rgb(146, 78, 34)))
                        .corner_radius(egui::CornerRadius::same(16))
                        .inner_margin(egui::Margin::same(20))
                        .show(main, |hero| {
                            hero.horizontal(|hero| {
                                hero.vertical(|copy| {
                                    copy.label(
                                        RichText::new("PHOINEX / LAUNCHPAD")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(255, 184, 74)),
                                    );
                                    copy.add_space(7.0);
                                    copy.label(
                                        RichText::new("Make every session\nfeel like yours.")
                                            .size(30.0)
                                            .strong()
                                            .color(Color32::from_rgb(255, 244, 226)),
                                    );
                                    copy.add_space(6.0);
                                    copy.label(
                                        RichText::new("A cleaner home for your Roblox games.")
                                            .color(Color32::from_rgb(211, 183, 151)),
                                    );
                                    copy.add_space(14.0);
                                    copy.horizontal(|actions| {
                                        if primary_button(actions, "Launch Roblox") {
                                            self.launch_client();
                                        }
                                        if actions.button("Browse games").clicked() {
                                            self.section = Section::Profiles;
                                            self.selected_game_id = None;
                                        }
                                        if actions.button(if linked_count == 0 {
                                            "Connect Roblox"
                                        } else {
                                            "Manage accounts"
                                        }).clicked() {
                                            self.section = Section::Accounts;
                                        }
                                    });
                                });
                                hero.with_layout(
                                    egui::Layout::right_to_left(Align::Center),
                                    |art| {
                                        if let Some(texture) = &hero_logo {
                                            art.add(
                                                egui::Image::new((
                                                    texture.id(),
                                                    egui::vec2(112.0, 112.0),
                                                ))
                                                .tint(Color32::from_rgb(255, 195, 108)),
                                            );
                                        } else {
                                            art.label(
                                                RichText::new("✦")
                                                    .size(84.0)
                                                    .strong()
                                                    .color(Color32::from_rgb(255, 184, 74)),
                                            );
                                        }
                                    },
                                );
                            });
                        });

                    main.add_space(14.0);
                    main.horizontal(|stats| {
                        metric_card(
                            stats,
                            "LINKED ACCOUNTS",
                            &profile_count,
                            "Verified with Roblox",
                        );
                        metric_card(
                            stats,
                            "YOUR GAMES",
                            &game_count,
                            "Saved public experiences",
                        );
                        metric_card(stats, "BUILT-IN TOOLS", "11", "Phoinex modules");
                    });

                    let discovery_games = self
                        .catalog_sorts
                        .first()
                        .map(|sort| sort.games.clone())
                        .unwrap_or_default();
                    let discovery_images = self.catalog_images.clone();
                    main.add_space(20.0);
                    main.horizontal(|heading| {
                        heading.label(
                            RichText::new("TRENDING EXPERIENCES")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        heading.with_layout(
                            egui::Layout::right_to_left(Align::Center),
                            |heading| {
                                if heading.link("Open full catalogue").clicked() {
                                    self.section = Section::Profiles;
                                }
                            },
                        );
                    });
                    if discovery_games.is_empty() {
                        main.horizontal(|loading| {
                            if self.catalog_loading {
                                loading.add(egui::Spinner::new());
                                loading.label(
                                    RichText::new("Loading live Roblox Discover games…")
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            } else if let Some(error) = &self.catalog_error {
                                loading.colored_label(Color32::LIGHT_RED, error);
                            } else {
                                loading.label(
                                    RichText::new("No live games were returned yet.")
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            }
                        });
                    } else {
                        main.horizontal_wrapped(|cards| {
                            for game in discovery_games.iter().take(4) {
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(23, 19, 17))
                                    .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                                    .corner_radius(egui::CornerRadius::same(10))
                                    .inner_margin(9.0)
                                    .show(cards, |card| {
                                        card.set_min_width(206.0);
                                        card.set_max_width(232.0);
                                        card.set_min_height(142.0);
                                        if let Some(texture) = discovery_images.get(&game.universe_id) {
                                            card.add(egui::Image::new((
                                                texture.id(),
                                                egui::vec2(206.0, 84.0),
                                            )));
                                        } else {
                                            let (rect, _) = card.allocate_exact_size(
                                                egui::vec2(206.0, 84.0),
                                                egui::Sense::hover(),
                                            );
                                            card.painter().rect_filled(
                                                rect,
                                                egui::CornerRadius::same(6),
                                                Color32::from_rgb(48, 30, 20),
                                            );
                                        }
                                        card.label(
                                            RichText::new(&game.name)
                                                .strong()
                                                .color(Color32::from_rgb(248, 241, 229)),
                                        );
                                        card.label(
                                            RichText::new(format!("{} playing", game.player_count))
                                                .small()
                                                .color(Color32::from_rgb(246, 179, 69)),
                                        );
                                        card.horizontal(|actions| {
                                            if primary_button(actions, "Play") {
                                                self.place_id = game.root_place_id.to_string();
                                                self.launch_place();
                                            }
                                            if actions.small_button("Save").clicked() {
                                                self.save_catalog_game(game);
                                            }
                                        });
                                    });
                            }
                        });
                    }

                    main.add_space(20.0);
                    main.horizontal(|heading| {
                        heading.label(
                            RichText::new("YOUR GAMES")
                                .size(18.0)
                                .strong()
                                .color(Color32::from_rgb(248, 241, 229)),
                        );
                        heading.with_layout(
                            egui::Layout::right_to_left(Align::Center),
                            |heading| {
                                if heading.link("View library").clicked() {
                                    self.section = Section::Profiles;
                                    self.selected_game_id = None;
                                }
                            },
                        );
                    });
                    main.label(
                        RichText::new("Pick up where you left off.")
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
                    );
                    main.add_space(9.0);

                    if saved_games.is_empty() {
                        empty_panel(
                            main,
                            "Your library is waiting",
                            "Save a public Roblox place ID in Games and your shortcuts will appear here.",
                        );
                        main.add_space(8.0);
                        if primary_button(main, "Add your first game") {
                            self.section = Section::Profiles;
                            self.selected_game_id = None;
                        }
                    } else {
                        main.horizontal_wrapped(|cards| {
                            for game in saved_games.iter().take(6) {
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(23, 19, 17))
                                    .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                                    .corner_radius(egui::CornerRadius::same(11))
                                    .inner_margin(10.0)
                                    .show(cards, |card| {
                                        card.set_min_width(204.0);
                                        card.set_min_height(148.0);
                                        let saved_icon = self.saved_game_images.get(&game.place_id).cloned();
                                        card.horizontal(|content| {
                                            if let Some(texture) = saved_icon {
                                                content.add(egui::Image::new((
                                                    texture.id(),
                                                    egui::vec2(66.0, 66.0),
                                                )));
                                            } else {
                                                content.allocate_ui_with_layout(
                                                    egui::vec2(66.0, 66.0),
                                                    egui::Layout::top_down(Align::Center),
                                                    |placeholder| {
                                                        placeholder.label(
                                                            RichText::new("ROBLOX")
                                                                .small()
                                                                .strong()
                                                                .color(Color32::from_rgb(205, 146, 69)),
                                                        );
                                                        placeholder.label(
                                                            RichText::new("Artwork unavailable")
                                                                .small()
                                                                .color(Color32::from_rgb(133, 116, 100)),
                                                        );
                                                    },
                                                );
                                            }
                                            content.vertical(|details| {
                                                details.set_min_width(112.0);
                                                details.label(
                                                    RichText::new(&game.name)
                                                        .strong()
                                                        .color(Color32::from_rgb(248, 241, 229)),
                                                );
                                                details.label(
                                                    RichText::new(format!("PLACE {}", game.place_id))
                                                        .small()
                                                        .monospace()
                                                        .color(Color32::from_rgb(169, 151, 132)),
                                                );
                                                details.label(
                                                    RichText::new(if game.last_launched_at_unix > 0 {
                                                        "Played before"
                                                    } else {
                                                        "Saved · not launched yet"
                                                    })
                                                    .small()
                                                    .color(Color32::from_rgb(205, 146, 69)),
                                                );
                                            });
                                        });
                                        card.add_space(4.0);
                                        card.horizontal(|actions| {
                                            if primary_button(actions, "Play") {
                                                self.launch_saved_profile(game.id);
                                            }
                                            if actions.small_button("Details").clicked() {
                                                self.selected_game_id = Some(game.id);
                                                self.section = Section::Profiles;
                                            }
                                        });
                                    });
                                cards.add_space(7.0);
                            }
                        });
                    }
                },
            );

            ui.add_space(14.0);
            ui.allocate_ui_with_layout(
                egui::vec2(right_width, content_height),
                egui::Layout::top_down(Align::Min),
                |side| {
                    side.set_min_width(right_width);

                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 18, 16))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(14.0)
                        .show(side, |panel| {
                            panel.label(
                                RichText::new("YOUR PROFILE")
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            panel.add_space(8.0);
                            if let Some(profile) = &active {
                                panel.label(
                                    RichText::new(&profile.display_name)
                                        .size(19.0)
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                panel.label(
                                    RichText::new(format!("@{}", profile.username))
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                                panel.label(
                                    RichText::new(format!("Roblox ID · {}", profile.user_id))
                                        .small()
                                        .monospace()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                                let (account_state, account_color) =
                                    if matches!(&profile.auth_state, AuthState::Linked { .. }) {
                                        ("● LINKED WITH ROBLOX", Color32::from_rgb(137, 184, 128))
                                    } else {
                                        ("○ LOCAL PROFILE ONLY", Color32::from_rgb(169, 151, 132))
                                    };
                                panel.label(
                                    RichText::new(account_state)
                                        .small()
                                        .strong()
                                        .color(account_color),
                                );
                            } else {
                                panel.label(
                                    RichText::new("Connect your Roblox account")
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                panel.label(
                                    RichText::new("Link your identity securely using Roblox's official sign-in.")
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                            }
                            panel.add_space(10.0);
                            if panel.button("Manage accounts").clicked() {
                                self.section = Section::Accounts;
                            }
                        });

                    side.add_space(12.0);

                    #[cfg(windows)]
                    let client_state: (&str, &str) = if self.monitor_rows.is_empty() {
                        ("NOT DETECTED", "Open Roblox to see live process telemetry.")
                    } else {
                        ("RUNNING", "Official Roblox Player process detected.")
                    };
                    #[cfg(not(windows))]
                    let client_state: (&str, &str) = (
                        "WINDOWS BUILD",
                        "Live process monitoring is available on Windows x64.",
                    );

                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 18, 16))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(14.0)
                        .show(side, |panel| {
                            panel.label(
                                RichText::new("ROBLOX CLIENT")
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            panel.add_space(8.0);
                            panel.horizontal(|row| {
                                let state_color = if client_state.0 == "RUNNING" {
                                    Color32::from_rgb(246, 179, 69)
                                } else {
                                    Color32::from_rgb(203, 75, 49)
                                };
                                row.label(
                                    RichText::new("●")
                                        .size(13.0)
                                        .color(state_color),
                                );
                                row.label(
                                    RichText::new(client_state.0)
                                        .strong()
                                        .color(state_color),
                                );
                            });
                            panel.label(
                                RichText::new(client_state.1)
                                    .small()
                                    .color(Color32::from_rgb(169, 151, 132)),
                            );
                            panel.add_space(7.0);
                            if panel.button("Open process monitor").clicked() {
                                self.section = Section::Monitor;
                            }
                        });

                    side.add_space(12.0);

                    if let Some(featured) = saved_games.first() {
                        egui::Frame::new()
                            .fill(Color32::from_rgb(31, 20, 15))
                            .stroke(Stroke::new(1.0, Color32::from_rgb(112, 58, 27)))
                            .corner_radius(egui::CornerRadius::same(12))
                            .inner_margin(14.0)
                            .show(side, |panel| {
                                panel.label(
                                    RichText::new("FEATURED FROM YOUR LIBRARY")
                                        .small()
                                        .strong()
                                        .color(Color32::from_rgb(255, 184, 74)),
                                );
                                panel.add_space(8.0);
                                panel.label(
                                    RichText::new(&featured.name)
                                        .size(17.0)
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                panel.label(
                                    RichText::new(format!("Public place · {}", featured.place_id))
                                        .small()
                                        .color(Color32::from_rgb(169, 151, 132)),
                                );
                                panel.add_space(8.0);
                                if primary_button(panel, "Launch featured game") {
                                    self.launch_saved_profile(featured.id);
                                }
                                if panel.small_button("View details").clicked() {
                                    self.selected_game_id = Some(featured.id);
                                    self.section = Section::Profiles;
                                }
                            });
                    } else {
                        info_tile(
                            side,
                            "YOUR LIBRARY",
                            "Save public experiences to create your own launch collection.",
                        );
                    }

                    side.add_space(12.0);
                    egui::Frame::new()
                        .fill(Color32::from_rgb(22, 18, 16))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(12))
                        .inner_margin(14.0)
                        .show(side, |panel| {
                            panel.label(
                                RichText::new("QUICK ACCESS")
                                    .small()
                                    .strong()
                                    .color(Color32::from_rgb(246, 179, 69)),
                            );
                            for (section, label) in [
                                (Section::Profiles, "Games library"),
                                (Section::Accounts, "Roblox accounts"),
                                (Section::Modules, "Feature library"),
                                (Section::Screenshots, "Screenshot Vault"),
                            ] {
                                if panel.button(label).clicked() {
                                    self.section = section;
                                    self.selected_game_id = None;
                                }
                            }
                        });
                },
            );
        });
    }

    fn render_accounts(&mut self, ui: &mut egui::Ui) {
        let gold = Color32::from_rgb(246, 179, 69);
        let orange = Color32::from_rgb(237, 111, 38);
        let text = Color32::from_rgb(248, 241, 229);
        let muted = Color32::from_rgb(169, 151, 132);
        let surface = Color32::from_rgb(22, 17, 14);
        let border = Color32::from_rgb(66, 43, 29);

        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new("ROBLOX IDENTITY").small().strong().color(gold));
                ui.label(RichText::new("Your accounts").size(28.0).strong().color(text));
                ui.label(
                    RichText::new("Connect Roblox securely, manage linked identities and switch your Phoinex profile.")
                        .color(muted),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if self.oauth_login_pending {
                    ui.spinner();
                    ui.label(RichText::new("WAITING FOR ROBLOX").small().strong().color(gold));
                } else {
                    ui.label(RichText::new("OFFICIAL OAUTH").small().strong().color(muted));
                }
            });
        });
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(34, 20, 13))
            .stroke(Stroke::new(1.2, Color32::from_rgb(137, 76, 34)))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(egui::Margin::same(20))
            .show(ui, |hero| {
                hero.horizontal(|hero| {
                    hero.vertical(|copy| {
                        copy.label(RichText::new("ROBLOX ACCOUNT LINKING").small().strong().color(gold));
                        copy.add_space(6.0);
                        copy.label(
                            RichText::new("Sign in with Roblox.")
                                .size(26.0)
                                .strong()
                                .color(text),
                        );
                        copy.label(
                            RichText::new("Authorise Phoinex through Roblox's own sign-in and consent screen.")
                                .color(Color32::from_rgb(211, 183, 151)),
                        );
                        copy.add_space(12.0);
                        copy.add_enabled_ui(
                            !self.oauth_login_pending
                                && roblox_oauth::validate_client_id(&self.roblox_oauth_client_id),
                            |actions| {
                            if primary_button(actions, "Continue with Roblox") {
                                self.start_roblox_login();
                            }
                        });
                        copy.add_space(5.0);
                        copy.label(
                            RichText::new("No password entry, browser-cookie access or .ROBLOSECURITY handling.")
                                .small()
                                .color(Color32::from_rgb(194, 166, 140)),
                        );
                    });
                    hero.with_layout(Layout::right_to_left(Align::Center), |art| {
                        art.label(
                            RichText::new("R")
                                .size(76.0)
                                .strong()
                                .color(orange),
                        );
                    });
                });
            });

        ui.add_space(14.0);
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(
                    RichText::new("LINKED ACCOUNTS")
                        .small()
                        .strong()
                        .color(gold),
                );
                ui.label(RichText::new("Saved on this PC").strong().color(text));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let linked_count = self
                    .profiles()
                    .iter()
                    .filter(|profile| matches!(&profile.auth_state, AuthState::Linked { .. }))
                    .count();
                ui.label(
                    RichText::new(format!("{linked_count} LINKED"))
                        .small()
                        .strong()
                        .color(gold),
                );
            });
        });
        ui.add_space(8.0);

        let profiles = self.profiles();
        let active_id = self
            .accounts
            .as_ref()
            .and_then(AccountStore::active_profile_id);
        if profiles.is_empty() {
            empty_panel(
                ui,
                "No Roblox accounts linked",
                "Continue with Roblox above to add your first account. Your identity is verified through the official OAuth user-info endpoint.",
            );
        }

        for profile in profiles {
            let linked = matches!(&profile.auth_state, AuthState::Linked { .. });
            egui::Frame::new()
                .fill(surface)
                .stroke(Stroke::new(
                    1.0,
                    if active_id == Some(profile.id) {
                        orange
                    } else {
                        border
                    },
                ))
                .corner_radius(egui::CornerRadius::same(10))
                .inner_margin(14.0)
                .show(ui, |card| {
                    card.horizontal(|card| {
                        card.allocate_ui(egui::vec2(42.0, 42.0), |avatar| {
                            egui::Frame::new()
                                .fill(Color32::from_rgb(54, 32, 20))
                                .corner_radius(egui::CornerRadius::same(21))
                                .inner_margin(7.0)
                                .show(avatar, |avatar| {
                                    avatar.centered_and_justified(|avatar| {
                                        avatar.label(
                                            RichText::new(
                                                profile
                                                    .display_name
                                                    .chars()
                                                    .next()
                                                    .unwrap_or('R')
                                                    .to_uppercase()
                                                    .to_string(),
                                            )
                                            .size(21.0)
                                            .strong()
                                            .color(gold),
                                        );
                                    });
                                });
                        });
                        card.vertical(|details| {
                            details.label(
                                RichText::new(&profile.display_name)
                                    .size(17.0)
                                    .strong()
                                    .color(text),
                            );
                            details.label(
                                RichText::new(format!(
                                    "@{}  ·  {}",
                                    profile.username, profile.user_id
                                ))
                                .small()
                                .monospace()
                                .color(muted),
                            );
                            details.horizontal(|details| {
                                details.label(
                                    RichText::new(if linked {
                                        "● LINKED WITH ROBLOX"
                                    } else {
                                        "○ LOCAL PROFILE ONLY"
                                    })
                                    .small()
                                    .strong()
                                    .color(if linked {
                                        Color32::from_rgb(137, 184, 128)
                                    } else {
                                        muted
                                    }),
                                );
                                if active_id == Some(profile.id) {
                                    details.label(
                                        RichText::new("ACTIVE IN PHOINEX")
                                            .small()
                                            .strong()
                                            .color(gold),
                                    );
                                }
                            });
                        });
                        card.with_layout(Layout::right_to_left(Align::Center), |actions| {
                            if actions.button("Remove").clicked() {
                                self.remove_account(profile.id);
                            }
                            if active_id != Some(profile.id) && actions.button("Switch").clicked() {
                                self.activate_account(profile.id);
                            }
                            if linked
                                && !self.oauth_login_pending
                                && actions.button("Refresh link").clicked()
                            {
                                self.refresh_roblox_link(profile.user_id);
                            }
                        });
                    });
                });
            ui.add_space(7.0);
        }

        ui.add_space(14.0);
        egui::Frame::new()
            .fill(surface)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(egui::CornerRadius::same(10))
            .inner_margin(15.0)
            .show(ui, |settings| {
                settings.label(RichText::new("ONE-TIME OAUTH SETUP").small().strong().color(gold));
                settings.add_space(5.0);
                settings.label(
                    RichText::new("Create a private OAuth app in the Roblox Creator Dashboard. Select the Account Linking Tools category and the openid and profile scopes.")
                        .color(text),
                );
                settings.hyperlink_to("Read Roblox OAuth app registration instructions", "https://create.roblox.com/docs/cloud/auth/oauth2-registration");
                settings.add_space(9.0);
                settings.label(RichText::new("CLIENT ID").small().strong().color(muted));
                settings.horizontal(|settings| {
                    settings.add_sized(
                        [340.0, 36.0],
                        TextEdit::singleline(&mut self.roblox_oauth_client_id)
                            .hint_text("Numeric Roblox OAuth Client ID"),
                    );
                    if primary_button(settings, "Save Client ID") {
                        self.save_roblox_oauth_client_id();
                    }
                });
                settings.add_space(6.0);
                settings.label(
                    RichText::new("Register this exact redirect URL in the Roblox OAuth app:")
                        .small()
                        .color(muted),
                );
                settings.horizontal(|settings| {
                    settings.label(RichText::new("http://localhost:53682/oauth/callback").monospace().color(text));
                    if settings.small_button("Copy").clicked() {
                        settings.ctx().copy_text("http://localhost:53682/oauth/callback".to_owned());
                    }
                });
                settings.label(
                    RichText::new("Only the public Client ID is saved here. Do not enter the app secret. Phoinex uses PKCE as a public desktop client.")
                        .small()
                        .color(muted),
                );
            });

        ui.add_space(12.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(18, 16, 14))
            .stroke(Stroke::new(1.0, Color32::from_rgb(49, 37, 28)))
            .corner_radius(egui::CornerRadius::same(9))
            .inner_margin(12.0)
            .show(ui, |note| {
                note.label(RichText::new("IMPORTANT DISTINCTION").small().strong().color(gold));
                note.label(
                    RichText::new("This links your Roblox identity to Phoinex. It does not sign the separate Roblox Player app in or switch the account currently used by that game client.")
                        .small()
                        .color(muted),
                );
            });

        ui.add_space(10.0);
        ui.collapsing("Add a local-only profile (manual)", |ui| {
            ui.label(
                RichText::new("Use this only for a label that you do not want to authenticate.")
                    .small()
                    .color(muted),
            );
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label("Username");
                    ui.add_sized(
                        [190.0, 34.0],
                        TextEdit::singleline(&mut self.username).hint_text("Roblox username"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label("Display name");
                    ui.add_sized(
                        [190.0, 34.0],
                        TextEdit::singleline(&mut self.display_name).hint_text("Display name"),
                    );
                });
                ui.vertical(|ui| {
                    ui.label("User ID");
                    ui.add_sized(
                        [150.0, 34.0],
                        TextEdit::singleline(&mut self.user_id).hint_text("Numeric ID"),
                    );
                });
                ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
                    if primary_button(ui, "Save local profile") {
                        self.add_account();
                    }
                });
            });
        });
    }

    fn render_screenshots(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Screenshot Vault").size(24.0).strong());
        ui.label(
            RichText::new("Browse image files in the folder you selected. Phoinex does not scan Roblox installation folders or read image contents during indexing.")
                .color(Color32::from_rgb(169, 151, 132)),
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
                .fill(Color32::from_rgb(22, 18, 16))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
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
                            .color(Color32::from_rgb(169, 151, 132)),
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
                .fill(Color32::from_rgb(22, 18, 16))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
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
                            .color(Color32::from_rgb(246, 179, 69)),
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
                .color(Color32::from_rgb(169, 151, 132)),
        );
    }

    fn render_modules(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Feature library").size(24.0).strong());
        ui.label(
            RichText::new("The registry and JSON configuration schemas are embedded. Every row shows the actual runtime status; written specifications are not presented as finished features.")
                .color(Color32::from_rgb(169, 151, 132)),
        );
        ui.add_space(14.0);

        let features = [
            (
                "Frame Pacer",
                "Advisory settings only; no Roblox client cap or ETW telemetry.",
                "Planned",
            ),
            (
                "Phoinex Asset Packs",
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
                .fill(Color32::from_rgb(22, 18, 16))
                .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
                .corner_radius(egui::CornerRadius::same(7))
                .inner_margin(12.0)
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!("{:02}", index + 1))
                                .monospace()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name).strong());
                            ui.label(
                                RichText::new(description)
                                    .small()
                                    .color(Color32::from_rgb(169, 151, 132)),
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
                                Color32::from_rgb(246, 179, 69)
                            };
                            ui.label(RichText::new(state).small().color(color));
                        });
                    });
                });
            ui.add_space(6.0);
        }

        ui.add_space(12.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("PHOINEX DATA PACKS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Import themes or profile data from a .phenoixpack ZIP. Archives are unsigned; SHA-256 checks integrity only, not publisher identity. Files are never executed.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add(TextEdit::singleline(&mut self.pack_archive_path).hint_text("Full path to .phenoixpack archive"));
                egui::ComboBox::from_label("Pack type")
                    .selected_text(self.pack_kind.label())
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut self.pack_kind, phenoix_mods::packs::PackKind::Theme, "Phoinex theme assets");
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
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                if let Some(error) = &self.pack_backup_error {
                    ui.colored_label(Color32::LIGHT_RED, error);
                } else if self.pack_backups.is_empty() {
                    ui.label(
                        RichText::new("No previous pack versions are currently saved.")
                            .small()
                            .color(Color32::from_rgb(169, 151, 132)),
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
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                    }
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("SCREENSHOT EFFECTS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Apply a preset to a user-selected image. The source file is never overwritten.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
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
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("READ-ONLY FFLAG CATALOGUE").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Compare two JSON snapshots you choose. Phoinex does not search for or write Roblox configuration.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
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
                            phenoix_mods::fflag::ChangeKind::Changed => ("CHANGED", Color32::from_rgb(246, 179, 69)),
                        };
                        let before = change.before.as_ref().map(ToString::to_string).unwrap_or_else(|| "—".to_owned());
                        let after = change.after.as_ref().map(ToString::to_string).unwrap_or_else(|| "—".to_owned());
                        ui.label(RichText::new(format!("{label}  {}", change.key)).strong().color(color));
                        ui.label(RichText::new(format!("{before}  →  {after}")).monospace().small().color(Color32::from_rgb(169, 151, 132)));
                    }
                }
            });

        ui.add_space(10.0);
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("NETWORK HELPER").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(RichText::new("Tests TCP connectivity to three fixed public Roblox HTTPS endpoints. No port scanning or host discovery.").small().color(Color32::from_rgb(169, 151, 132)));
                ui.add_space(8.0);
                if self.network_receiver.is_some() {
                    ui.label(RichText::new("Checking DNS and TCP connectivity…").small().color(Color32::from_rgb(169, 151, 132)));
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
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(RichText::new("AUDIO BUS").small().strong().color(Color32::from_rgb(246, 179, 69)));
                ui.label(
                    RichText::new("Read and adjust the official Roblox Player's active Windows audio session. The system master volume and other applications are never changed.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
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
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("RAM PARKER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label(
                    RichText::new(
                        "Optional: lower the exact Roblox Player process to Windows below-normal priority. This can reduce game responsiveness. No process memory, game files, threads or client settings are changed. Phoinex restores the previous priority on normal close; forced termination may require a manual reset in Task Manager.",
                    )
                    .small()
                    .color(Color32::from_rgb(169, 151, 132)),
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
                        .color(Color32::from_rgb(169, 151, 132)),
                );
            });
        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(14.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("ACTIVITY SANITISER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                ui.label(
                    RichText::new("Uses Discord's local desktop IPC. It never reads Discord credentials and never sends server or private-server links.")
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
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
                            Color32::from_rgb(169, 151, 132)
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
                        .color(Color32::from_rgb(169, 151, 132)),
                );
            });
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
            RichText::new("Configure Phoinex-owned feature settings using Base → Account → Game inheritance. Values are local JSON data and never written into Roblox files.")
                .color(Color32::from_rgb(169, 151, 132)),
        );
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29)))
            .corner_radius(egui::CornerRadius::same(8))
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.label(
                    RichText::new("CONFIGURATION TARGET")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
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
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.label(
                    RichText::new(format!("Game layer: {game}"))
                        .small()
                        .color(Color32::from_rgb(169, 151, 132)),
                );
                ui.add_space(12.0);
                ui.label(
                    RichText::new("JSON OBJECT")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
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
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    egui::ScrollArea::vertical()
                        .max_height(220.0)
                        .show(ui, |ui| {
                            ui.label(RichText::new(preview).monospace());
                        });
                }
            });

        ui.add_space(14.0);
        egui::Frame::new().fill(Color32::from_rgb(24,20,18)).stroke(Stroke::new(1.0,Color32::from_rgb(58,41,32))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui,|ui|{
            ui.label(RichText::new("FEATURE CONFIG SHARE CODE").small().strong().color(Color32::from_rgb(255,122,26)));
            ui.label(RichText::new("Share one feature's JSON settings. Codes contain no account IDs, profile names or Roblox credentials. Import only loads the data into this editor; Save layer still performs schema validation.").small().color(Color32::from_rgb(165,154,143)));
            ui.add_space(8.0);
            ui.add(TextEdit::multiline(&mut self.config_share_code).code_editor().desired_width(f32::INFINITY).desired_rows(3));
            ui.horizontal(|ui|{
                if primary_button(ui,"Generate share code"){self.generate_config_share_code();}
                if ui.button("Load share code into editor").clicked(){self.load_config_share_code();}
            });
        });

        if let Some(error) = &self.config_storage_error {
            ui.add_space(10.0);
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Configuration storage error: {error}"),
            );
        }
    }

    fn render_roblox_catalog(&mut self, ui: &mut egui::Ui) {
        let context = ui.ctx().clone();
        self.load_cached_catalog_images(&context);
        if !self.catalog_requested {
            self.start_catalog_discovery(context.clone(), false);
        }

        let saved_place_ids = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default()
            .into_iter()
            .map(|profile| profile.place_id)
            .collect::<Vec<_>>();
        self.start_saved_place_images(saved_place_ids, context.clone());

        egui::Frame::new()
            .fill(Color32::from_rgb(25, 18, 14))
            .stroke(Stroke::new(1.2, Color32::from_rgb(112, 58, 27)))
            .corner_radius(egui::CornerRadius::same(14))
            .inner_margin(16.0)
            .show(ui, |panel| {
                panel.label(
                    RichText::new("ROBLOX DISCOVER")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(255, 184, 74)),
                );
                panel.add_space(5.0);
                panel.label(
                    RichText::new("Explore the real Roblox games catalogue.")
                        .size(23.0)
                        .strong()
                        .color(Color32::from_rgb(248, 241, 229)),
                );
                panel.label(
                    RichText::new("Live public categories, keyword search, player counts and game artwork from Roblox.")
                        .small()
                        .color(Color32::from_rgb(185, 163, 140)),
                );
                panel.add_space(12.0);

                let mut submit_search = false;
                let mut show_discover = false;
                let mut refresh = false;
                panel.horizontal_wrapped(|bar| {
                    bar.add_sized(
                        [330.0, 34.0],
                        TextEdit::singleline(&mut self.catalog_query)
                            .hint_text("Search Roblox games…"),
                    );
                    if primary_button(bar, "Search Roblox") {
                        submit_search = true;
                    }
                    if bar.button("Discover").clicked() {
                        show_discover = true;
                    }
                    if bar.button("Refresh catalogue").clicked() {
                        refresh = true;
                    }
                });

                if submit_search {
                    self.start_catalog_search(None, false, context.clone());
                }
                if show_discover {
                    self.catalog_error = None;
                    self.start_catalog_sort_content(
                        self.catalog_selected_sort,
                        None,
                        false,
                        context.clone(),
                    );
                }
                if refresh {
                    self.catalog_requested = false;
                    self.start_catalog_discovery(context.clone(), true);
                }

                if !self.catalog_is_search && !self.catalog_sorts.is_empty() {
                    panel.add_space(10.0);
                    panel.label(
                        RichText::new("DISCOVER CATEGORIES")
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    let mut requested_sort = None;
                    panel.horizontal_wrapped(|tabs| {
                        for (index, sort) in self.catalog_sorts.iter().enumerate() {
                            let selected = index == self.catalog_selected_sort;
                            let button = egui::Button::new(
                                RichText::new(&sort.display_name)
                                    .strong()
                                    .color(if selected {
                                        Color32::from_rgb(255, 198, 105)
                                    } else {
                                        Color32::from_rgb(205, 185, 164)
                                    }),
                            )
                            .fill(if selected {
                                Color32::from_rgb(68, 39, 21)
                            } else {
                                Color32::from_rgb(31, 24, 20)
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if selected {
                                    Color32::from_rgb(207, 112, 43)
                                } else {
                                    Color32::from_rgb(64, 44, 31)
                                },
                            ))
                            .corner_radius(egui::CornerRadius::same(7));
                            if tabs.add(button).clicked() {
                                requested_sort = Some(index);
                            }
                        }
                    });
                    if let Some(index) = requested_sort {
                        self.start_catalog_sort_content(index, None, false, context.clone());
                    }
                } else if self.catalog_is_search {
                    panel.add_space(10.0);
                    panel.label(
                        RichText::new(format!("SEARCH RESULTS · {}", self.catalog_query.trim()))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                }

                if self.catalog_loading {
                    panel.add_space(10.0);
                    panel.horizontal(|loading| {
                        loading.add(egui::Spinner::new());
                        loading.label(
                            RichText::new("Loading live results from Roblox…")
                                .small()
                                .color(Color32::from_rgb(185, 163, 140)),
                        );
                    });
                }

                if let Some(error) = &self.catalog_error {
                    panel.add_space(9.0);
                    panel.colored_label(Color32::LIGHT_RED, error);
                }

                panel.add_space(12.0);
                panel.horizontal(|heading| {
                    heading.label(
                        RichText::new(format!("EXPERIENCES · {}", self.catalog_games.len()))
                            .small()
                            .strong()
                            .color(Color32::from_rgb(246, 179, 69)),
                    );
                    if self.catalog_is_search {
                        heading.label(
                            RichText::new("Roblox search results")
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                    } else if let Some(sort) = self.catalog_sorts.get(self.catalog_selected_sort) {
                        heading.label(
                            RichText::new(&sort.display_name)
                                .small()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                    }
                });
            });

        if self.catalog_games.is_empty() {
            if !self.catalog_loading && self.catalog_error.is_none() {
                ui.add_space(8.0);
                empty_panel(
                    ui,
                    "No catalogue results yet",
                    "Search for an experience or refresh Roblox Discover to load current categories.",
                );
            }
            return;
        }

        ui.add_space(10.0);
        let games = self.catalog_games.clone();
        ui.horizontal_wrapped(|cards| {
            for game in games {
                let image = self.catalog_images.get(&game.universe_id).cloned();
                egui::Frame::new()
                    .fill(Color32::from_rgb(23, 19, 17))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                    .corner_radius(egui::CornerRadius::same(11))
                    .inner_margin(11.0)
                    .show(cards, |card| {
                        card.set_min_width(270.0);
                        card.set_max_width(310.0);
                        card.set_min_height(184.0);
                        card.horizontal(|body| {
                            if let Some(texture) = image {
                                body.add(egui::Image::new((
                                    texture.id(),
                                    egui::vec2(104.0, 104.0),
                                )));
                            } else {
                                body.allocate_ui_with_layout(
                                    egui::vec2(104.0, 104.0),
                                    egui::Layout::top_down(Align::Center),
                                    |placeholder| {
                                        placeholder.label(
                                            RichText::new("ROBLOX")
                                                .small()
                                                .strong()
                                                .color(Color32::from_rgb(205, 146, 69)),
                                        );
                                        placeholder.label(
                                            RichText::new(if self.catalog_loading {
                                                "Artwork loading"
                                            } else {
                                                "Official artwork unavailable"
                                            })
                                            .small()
                                            .color(Color32::from_rgb(133, 116, 100)),
                                        );
                                    },
                                );
                            }

                            body.vertical(|details| {
                                details.set_min_width(150.0);
                                details.label(
                                    RichText::new(&game.name)
                                        .strong()
                                        .color(Color32::from_rgb(248, 241, 229)),
                                );
                                if !game.creator_name.is_empty() {
                                    details.label(
                                        RichText::new(format!("by {}", game.creator_name))
                                            .small()
                                            .color(Color32::from_rgb(169, 151, 132)),
                                    );
                                }
                                details.label(
                                    RichText::new(format!("{} playing", game.player_count))
                                        .small()
                                        .color(Color32::from_rgb(246, 179, 69)),
                                );
                                if game.is_sponsored {
                                    details.label(
                                        RichText::new("SPONSORED")
                                            .small()
                                            .strong()
                                            .color(Color32::from_rgb(237, 111, 38)),
                                    );
                                }
                                details.add_space(5.0);
                                if primary_button(details, "Play") {
                                    self.place_id = game.root_place_id.to_string();
                                    self.launch_place();
                                }
                                if details.small_button("Save to library").clicked() {
                                    self.save_catalog_game(&game);
                                }
                            });
                        });
                        card.hyperlink_to(
                            "Open on Roblox",
                            format!("https://www.roblox.com/games/{}", game.root_place_id),
                        );
                    });
                cards.add_space(7.0);
            }
        });

        if let Some(token) = self.catalog_next_page.clone() {
            ui.add_space(8.0);
            if primary_button(
                ui,
                if self.catalog_is_search {
                    "Load more Roblox search results"
                } else {
                    "Load more from this category"
                },
            ) {
                if self.catalog_is_search {
                    self.start_catalog_search(Some(token), true, context.clone());
                } else {
                    self.start_catalog_sort_content(
                        self.catalog_selected_sort,
                        Some(token),
                        true,
                        context.clone(),
                    );
                }
            }
        }

        ui.add_space(6.0);
        ui.label(
            RichText::new("Game details and artwork are supplied by Roblox. Phoinex opens the official Roblox experience page or launch flow.")
                .small()
                .color(Color32::from_rgb(133, 116, 100)),
        );
    }

    fn render_profiles(&mut self, ui: &mut egui::Ui) {
        let profiles = self
            .launch_profiles
            .as_ref()
            .map(LaunchProfileStore::list)
            .unwrap_or_default();
        let active_id = self
            .launch_profiles
            .as_ref()
            .and_then(LaunchProfileStore::active_profile_id);

        if let Some(selected_id) = self.selected_game_id {
            if let Some(game) = profiles
                .iter()
                .find(|profile| profile.id == selected_id)
                .cloned()
            {
                if ui.button("← Back to library").clicked() {
                    self.selected_game_id = None;
                }
                ui.add_space(10.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(33, 19, 14))
                    .stroke(Stroke::new(1.2, Color32::from_rgb(146, 78, 34)))
                    .corner_radius(egui::CornerRadius::same(15))
                    .inner_margin(22.0)
                    .show(ui, |hero| {
                        hero.label(
                            RichText::new("GAME DETAILS / LOCAL SHORTCUT")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(255, 184, 74)),
                        );
                        hero.add_space(8.0);
                        hero.label(
                            RichText::new(&game.name)
                                .size(30.0)
                                .strong()
                                .color(Color32::from_rgb(248, 241, 229)),
                        );
                        hero.label(
                            RichText::new(format!("Public Roblox place ID · {}", game.place_id))
                                .color(Color32::from_rgb(205, 177, 146)),
                        );
                        hero.add_space(16.0);
                        hero.horizontal(|actions| {
                            if primary_button(actions, "Launch experience") {
                                self.launch_saved_profile(game.id);
                            }
                            if actions.button("Delete shortcut").clicked() {
                                self.remove_launch_profile(game.id);
                                self.selected_game_id = None;
                            }
                        });
                        hero.hyperlink_to(
                            "Open the official Roblox game page",
                            format!("https://www.roblox.com/games/{}", game.place_id),
                        );
                    });

                ui.add_space(14.0);
                ui.horizontal(|stats| {
                    metric_card(stats, "SHORTCUT TYPE", "PUBLIC", "Place ID only");
                    metric_card(
                        stats,
                        "LAST LAUNCH",
                        if game.last_launched_at_unix > 0 {
                            "PLAYED"
                        } else {
                            "NOT YET"
                        },
                        if game.last_launched_at_unix > 0 {
                            "A successful launch is recorded"
                        } else {
                            "No successful launch recorded"
                        },
                    );
                    metric_card(
                        stats,
                        "LIBRARY STATUS",
                        if active_id == Some(game.id) {
                            "SELECTED"
                        } else {
                            "SAVED"
                        },
                        "Stored locally on this PC",
                    );
                });

                ui.add_space(12.0);
                egui::Frame::new()
                    .fill(Color32::from_rgb(22, 18, 16))
                    .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                    .corner_radius(egui::CornerRadius::same(10))
                    .inner_margin(15.0)
                    .show(ui, |details| {
                        details.label(
                            RichText::new("ABOUT THIS SHORTCUT")
                                .small()
                                .strong()
                                .color(Color32::from_rgb(246, 179, 69)),
                        );
                        details.add_space(6.0);
                        details.label(
                            RichText::new("Phoinex stores the experience name and public numeric place ID you supplied. Roblox owns the game information, live player counts, servers and catalogue data.")
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        details.add_space(8.0);
                        details.label(
                            RichText::new(format!("Saved on this device · {}", game.created_at_unix))
                                .small()
                                .monospace()
                                .color(Color32::from_rgb(169, 151, 132)),
                        );
                        if details.button("Select as current game").clicked() {
                            self.activate_launch_profile(game.id);
                        }
                    });
                return;
            } else {
                self.selected_game_id = None;
            }
        }

        self.render_roblox_catalog(ui);
        ui.add_space(22.0);

        ui.horizontal(|heading| {
            heading.vertical(|copy| {
                copy.label(
                    RichText::new("Your games")
                        .size(26.0)
                        .strong()
                        .color(Color32::from_rgb(248, 241, 229)),
                );
                copy.label(
                    RichText::new("A personal library of public Roblox experiences.")
                        .color(Color32::from_rgb(169, 151, 132)),
                );
            });
        });
        ui.add_space(16.0);

        egui::Frame::new()
            .fill(Color32::from_rgb(22, 18, 16))
            .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
            .corner_radius(egui::CornerRadius::same(12))
            .inner_margin(16.0)
            .show(ui, |form| {
                form.label(
                    RichText::new("ADD AN EXPERIENCE")
                        .small()
                        .strong()
                        .color(Color32::from_rgb(246, 179, 69)),
                );
                form.add_space(8.0);
                form.horizontal(|form| {
                    form.vertical(|form| {
                        form.label("Display name");
                        form.add_sized(
                            [280.0, 36.0],
                            TextEdit::singleline(&mut self.launch_profile_name)
                                .hint_text("e.g. Favourite experience"),
                        );
                    });
                    form.vertical(|form| {
                        form.label("Public place ID");
                        form.add_sized(
                            [210.0, 36.0],
                            TextEdit::singleline(&mut self.launch_profile_place_id)
                                .hint_text("Numeric place ID"),
                        );
                    });
                    form.with_layout(egui::Layout::bottom_up(Align::Min), |form| {
                        if primary_button(form, "Add to library") {
                            self.add_launch_profile();
                        }
                    });
                });
                form.add_space(6.0);
                form.label(
                    RichText::new(
                        "Public place IDs only. Private-server access codes are not accepted.",
                    )
                    .small()
                    .color(Color32::from_rgb(169, 151, 132)),
                );
            });

        ui.add_space(18.0);
        ui.horizontal(|heading| {
            heading.label(
                RichText::new(format!("SAVED EXPERIENCES · {}", profiles.len()))
                    .small()
                    .strong()
                    .color(Color32::from_rgb(246, 179, 69)),
            );
            heading.with_layout(egui::Layout::right_to_left(Align::Center), |heading| {
                if heading.link("Clear selection").clicked() {
                    self.selected_game_id = None;
                }
            });
        });
        ui.add_space(9.0);

        if profiles.is_empty() {
            empty_panel(
                ui,
                "Nothing in your library yet",
                "Add a name and a public Roblox place ID above. Your shortcuts stay on this device.",
            );
        } else {
            ui.horizontal_wrapped(|cards| {
                for profile in profiles {
                    egui::Frame::new()
                        .fill(Color32::from_rgb(23, 19, 17))
                        .stroke(Stroke::new(1.0, Color32::from_rgb(64, 44, 31)))
                        .corner_radius(egui::CornerRadius::same(11))
                        .inner_margin(12.0)
                        .show(cards, |card| {
                            card.set_min_width(218.0);
                            card.set_min_height(160.0);
                            let saved_icon = self.saved_game_images.get(&profile.place_id).cloned();
                            card.horizontal(|content| {
                                if let Some(texture) = saved_icon {
                                    content.add(egui::Image::new((
                                        texture.id(),
                                        egui::vec2(70.0, 70.0),
                                    )));
                                } else {
                                    content.allocate_ui_with_layout(
                                        egui::vec2(70.0, 70.0),
                                        egui::Layout::top_down(Align::Center),
                                        |placeholder| {
                                            placeholder.label(
                                                RichText::new("ROBLOX")
                                                    .small()
                                                    .strong()
                                                    .color(Color32::from_rgb(205, 146, 69)),
                                            );
                                            placeholder.label(
                                                RichText::new("Artwork unavailable")
                                                    .small()
                                                    .color(Color32::from_rgb(133, 116, 100)),
                                            );
                                        },
                                    );
                                }
                                content.vertical(|details| {
                                    details.set_min_width(115.0);
                                    details.label(
                                        RichText::new(&profile.name)
                                            .strong()
                                            .color(Color32::from_rgb(248, 241, 229)),
                                    );
                                    details.label(
                                        RichText::new(format!("PLACE {}", profile.place_id))
                                            .small()
                                            .monospace()
                                            .color(Color32::from_rgb(169, 151, 132)),
                                    );
                                    details.label(
                                        RichText::new(if active_id == Some(profile.id) {
                                            "CURRENTLY SELECTED"
                                        } else if profile.last_launched_at_unix > 0 {
                                            "PLAYED BEFORE"
                                        } else {
                                            "SAVED"
                                        })
                                        .small()
                                        .color(Color32::from_rgb(205, 146, 69)),
                                    );
                                });
                            });
                            card.add_space(5.0);
                            card.horizontal(|actions| {
                                if primary_button(actions, "Launch") {
                                    self.launch_saved_profile(profile.id);
                                }
                                if actions.small_button("Details").clicked() {
                                    self.selected_game_id = Some(profile.id);
                                }
                            });
                        });
                    cards.add_space(8.0);
                }
            });
        }

        if let Some(error) = &self.launch_profile_error {
            ui.add_space(8.0);
            ui.colored_label(
                Color32::LIGHT_RED,
                format!("Library storage error: {error}"),
            );
        }
    }

    fn render_diagnostics(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Diagnostics").size(24.0).strong());
        ui.label(RichText::new("Create a small, opt-in diagnostic bundle. Phoinex does not collect process memory, Roblox cookies, passwords or hardware IDs.").color(Color32::from_rgb(169, 151, 132)));
        ui.add_space(16.0);
        egui::Frame::new().fill(Color32::from_rgb(22, 18, 16)).stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui, |ui| {
            ui.label(RichText::new("REDACTED EXPORT").small().strong().color(Color32::from_rgb(246, 179, 69)));
            ui.add_space(6.0);
            ui.label("Includes application version, OS architecture, selected-profile count and timestamp.");
            ui.label(RichText::new("Review the archive before sharing it with anyone.").small().color(Color32::from_rgb(169, 151, 132)));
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
                .color(Color32::from_rgb(169, 151, 132)),
        );
        ui.add_space(16.0);
        egui::Frame::new().fill(Color32::from_rgb(22, 18, 16)).stroke(Stroke::new(1.0, Color32::from_rgb(56, 39, 29))).corner_radius(egui::CornerRadius::same(8)).inner_margin(16.0).show(ui, |ui| {
            ui.label(RichText::new("APPLICATION DATA").small().strong().color(Color32::from_rgb(246, 179, 69)));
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
            ui.label(RichText::new("SCREENSHOT LOCATION").small().strong().color(Color32::from_rgb(246, 179, 69)));
            ui.add_sized([520.0, 34.0], TextEdit::singleline(&mut self.screenshot_dir));
            ui.label(RichText::new("This folder is user-selected. Phoinex does not read the Roblox installation directory.").small().color(Color32::from_rgb(169, 151, 132)));
        });
        if let Some(error) = &self.storage_error {
            ui.add_space(10.0);
            ui.colored_label(Color32::LIGHT_RED, format!("Storage error: {error}"));
        }
    }
}

impl eframe::App for PhoinexApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.collect_network_probe();
        self.collect_roblox_oauth_result();
        self.collect_catalog_messages(ui.ctx());
        if self.brand_texture.is_none() {
            if let Ok(decoded) =
                image::load_from_memory(include_bytes!("../../../assets/brand/phoenix-mark.png"))
            {
                let rgba = decoded.to_rgba8();
                let dimensions = [rgba.width() as usize, rgba.height() as usize];
                let color_image =
                    egui::ColorImage::from_rgba_unmultiplied(dimensions, rgba.as_raw());
                self.brand_texture = Some(ui.ctx().load_texture(
                    "phoinex-brand-mark",
                    color_image,
                    egui::TextureOptions::LINEAR,
                ));
            }
        }
        #[cfg(windows)]
        self.refresh_process_metrics();
        ui.ctx().request_repaint_after(Duration::from_secs(1));

        let bg = Color32::from_rgb(9, 8, 8);
        let panel = Color32::from_rgb(21, 16, 13);
        let border = Color32::from_rgb(61, 40, 27);
        let text = Color32::from_rgb(248, 241, 229);
        let muted = Color32::from_rgb(169, 151, 132);
        let gold = Color32::from_rgb(246, 181, 73);
        let orange = Color32::from_rgb(237, 111, 38);
        let red = Color32::from_rgb(196, 56, 39);

        let mut visuals = egui::Visuals::dark();
        visuals.panel_fill = bg;
        visuals.window_fill = panel;
        visuals.override_text_color = Some(text);
        visuals.widgets.inactive.bg_fill = Color32::from_rgb(29, 24, 21);
        visuals.widgets.inactive.fg_stroke.color = muted;
        visuals.widgets.hovered.bg_fill = Color32::from_rgb(58, 35, 22);
        visuals.widgets.hovered.fg_stroke.color = gold;
        visuals.widgets.active.bg_fill = Color32::from_rgb(93, 48, 25);
        visuals.widgets.active.fg_stroke.color = text;
        visuals.selection.bg_fill = Color32::from_rgb(112, 62, 26);
        visuals.selection.stroke.color = text;
        ui.ctx().set_visuals(visuals);
        ui.spacing_mut().item_spacing = egui::vec2(10.0, 9.0);
        ui.spacing_mut().button_padding = egui::vec2(12.0, 8.0);
        ui.spacing_mut().interact_size.y = 36.0;

        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(bg).inner_margin(0.0))
            .show(ui, |ui| {
                let available = ui.available_size();
                let nav_width = if self.nav_expanded { 228.0 } else { 76.0 };

                ui.horizontal(|ui| {
                    let _nav = ui.allocate_ui_with_layout(
                        egui::vec2(nav_width, available.y),
                        egui::Layout::top_down(Align::Min),
                        |nav_ui| {
                            egui::Frame::new()
                                .fill(panel)
                                .stroke(Stroke::new(1.0, border))
                                .inner_margin(egui::Margin::same(10))
                                .show(nav_ui, |nav_ui| {
                                    nav_ui.set_width((nav_width - 20.0).max(44.0));
                                    nav_ui.horizontal(|brand| {
                                        if let Some(texture) = &self.brand_texture {
                                            brand.add(egui::Image::new((
                                                texture.id(),
                                                egui::vec2(38.0, 38.0),
                                            )));
                                        } else {
                                            brand.label(
                                                RichText::new("✦")
                                                    .size(26.0)
                                                    .strong()
                                                    .color(gold),
                                            );
                                        }
                                        if self.nav_expanded {
                                            brand.vertical(|brand| {
                                                brand.label(
                                                    RichText::new("PHOINEX")
                                                        .size(16.0)
                                                        .strong()
                                                        .color(text),
                                                );
                                                brand.label(
                                                    RichText::new("ROBLOX COMPANION")
                                                        .small()
                                                        .color(muted),
                                                );
                                            });
                                        }
                                        if brand
                                            .add_sized(
                                                [24.0, 28.0],
                                                egui::Button::new(
                                                    RichText::new(if self.nav_expanded { "‹" } else { "›" })
                                                        .size(18.0)
                                                        .strong()
                                                        .color(muted),
                                                )
                                                .fill(Color32::from_rgb(28, 29, 34))
                                                .stroke(Stroke::new(1.0, border))
                                                .corner_radius(egui::CornerRadius::same(7)),
                                            )
                                            .clicked()
                                        {
                                            self.nav_expanded = !self.nav_expanded;
                                        }
                                    });

                                    nav_ui.add_space(18.0);
                                    if self.nav_expanded {
                                        nav_ui.label(
                                            RichText::new("DISCOVER")
                                                .small()
                                                .strong()
                                                .color(gold),
                                        );
                                        nav_ui.add_space(5.0);
                                    }

                                    for (section, label, glyph) in [
                                        (Section::Home, "Launchpad", "⌂"),
                                        (Section::Profiles, "Games", "▣"),
                                        (Section::Accounts, "Accounts", "◎"),
                                        (Section::Communities, "Communities", "◈"),
                                        (Section::Marketplace, "Marketplace", "◇"),
                                        (Section::Chat, "Chat", "↗"),
                                    ] {
                                        let selected = self.section == section;
                                        let button_label = if self.nav_expanded {
                                            format!("{glyph}   {label}")
                                        } else {
                                            glyph.to_owned()
                                        };
                                        let button_width = nav_ui.available_width();
                                        if nav_ui
                                            .add_sized(
                                                [button_width, 40.0],
                                                egui::Button::new(
                                                    RichText::new(button_label)
                                                        .strong()
                                                        .color(if selected { gold } else { text }),
                                                )
                                                .fill(if selected {
                                                    Color32::from_rgb(63, 36, 22)
                                                } else {
                                                    panel
                                                })
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    if selected { orange } else { border },
                                                ))
                                                .corner_radius(egui::CornerRadius::same(8)),
                                            )
                                            .clicked()
                                        {
                                            self.section = section;
                                            self.selected_game_id = None;
                                            self.quick_actions_open = false;
                                        }
                                        nav_ui.add_space(4.0);
                                    }

                                    nav_ui.add_space(13.0);
                                    nav_ui.separator();
                                    nav_ui.add_space(9.0);
                                    if self.nav_expanded {
                                        nav_ui.label(
                                            RichText::new("TOOLS")
                                                .small()
                                                .strong()
                                                .color(gold),
                                        );
                                        nav_ui.add_space(5.0);
                                    }

                                    for (section, label, glyph) in [
                                        (Section::Monitor, "Process monitor", "▥"),
                                        (Section::Modules, "Feature library", "▤"),
                                        (Section::Configuration, "Configurations", "⚙"),
                                        (Section::Screenshots, "Screenshot Vault", "▧"),
                                        (Section::Diagnostics, "Diagnostics", "⌁"),
                                        (Section::Settings, "Settings", "⚒"),
                                    ] {
                                        let selected = self.section == section;
                                        let button_label = if self.nav_expanded {
                                            format!("{glyph}   {label}")
                                        } else {
                                            glyph.to_owned()
                                        };
                                        let button_width = nav_ui.available_width();
                                        if nav_ui
                                            .add_sized(
                                                [button_width, 36.0],
                                                egui::Button::new(
                                                    RichText::new(button_label)
                                                        .color(if selected { gold } else { muted }),
                                                )
                                                .fill(if selected {
                                                    Color32::from_rgb(63, 36, 22)
                                                } else {
                                                    panel
                                                })
                                                .stroke(Stroke::new(
                                                    1.0,
                                                    if selected { orange } else { border },
                                                ))
                                                .corner_radius(egui::CornerRadius::same(8)),
                                            )
                                            .clicked()
                                        {
                                            self.section = section;
                                            self.selected_game_id = None;
                                            self.quick_actions_open = false;
                                        }
                                        nav_ui.add_space(3.0);
                                    }

                                    nav_ui.with_layout(
                                        egui::Layout::bottom_up(Align::Min),
                                        |footer| {
                                            footer.add_space(8.0);
                                            if self.nav_expanded {
                                                footer.label(
                                                    RichText::new("UNOFFICIAL WINDOWS COMPANION")
                                                        .small()
                                                        .color(muted),
                                                );
                                            }
                                            footer.label(
                                                RichText::new(format!(
                                                    "v{}",
                                                    env!("CARGO_PKG_VERSION")
                                                ))
                                                .monospace()
                                                .small()
                                                .color(gold),
                                            );
                                        },
                                    );
                                });
                        },
                    );

                    ui.add_space(9.0);
                    let content_size = ui.available_size();
                    ui.allocate_ui_with_layout(
                        content_size,
                        egui::Layout::top_down(Align::Min),
                        |content| {
                            content.set_min_width(content_size.x.max(320.0));
                            content.set_min_height(content_size.y);
                            content.add_space(15.0);

                            egui::Frame::new()
                                .fill(panel)
                                .stroke(Stroke::new(1.0, border))
                                .corner_radius(egui::CornerRadius::same(10))
                                .inner_margin(egui::Margin::symmetric(12, 8))
                                .show(content, |bar| {
                                    bar.horizontal_wrapped(|bar| {
                                        bar.label(
                                            RichText::new("PHOINEX")
                                                .strong()
                                                .size(15.0)
                                                .color(text),
                                        );
                                        bar.label(
                                            RichText::new(" / ")
                                                .color(Color32::from_rgb(104, 86, 70)),
                                        );
                                        bar.label(
                                            RichText::new(self.section.title().to_ascii_uppercase())
                                                .small()
                                                .strong()
                                                .color(gold),
                                        );
                                        bar.add_space(8.0);
                                        bar.add_sized(
                                            [260.0, 32.0],
                                            TextEdit::singleline(&mut self.search_query)
                                                .hint_text("Search your library and tools…"),
                                        );
                                        if bar
                                            .button(if self.quick_actions_open {
                                                "Close actions"
                                            } else {
                                                "Quick actions"
                                            })
                                            .clicked()
                                        {
                                            self.quick_actions_open = !self.quick_actions_open;
                                        }
                                        let profile_label = self.active_profile().map(|profile| {
                                            if matches!(&profile.auth_state, AuthState::Linked { .. }) {
                                                format!("@{}", profile.username)
                                            } else {
                                                format!("{} · local", profile.display_name)
                                            }
                                        }).unwrap_or_else(|| "Link Roblox".to_owned());
                                        if bar
                                            .button(format!("◎ {profile_label}"))
                                            .clicked()
                                        {
                                            self.section = Section::Accounts;
                                            self.selected_game_id = None;
                                        }
                                        bar.with_layout(
                                            egui::Layout::right_to_left(Align::Center),
                                            |bar| {
                                                bar.label(
                                                    RichText::new(format!(
                                                        "v{}",
                                                        env!("CARGO_PKG_VERSION")
                                                    ))
                                                    .monospace()
                                                    .small()
                                                    .color(gold),
                                                );
                                            },
                                        );
                                    });
                                });

                            if self.quick_actions_open {
                                content.add_space(9.0);
                                egui::Frame::new()
                                    .fill(Color32::from_rgb(25, 20, 17))
                                    .stroke(Stroke::new(1.0, border))
                                    .corner_radius(egui::CornerRadius::same(10))
                                    .inner_margin(12.0)
                                    .show(content, |actions| {
                                        actions.horizontal_wrapped(|actions| {
                                            actions.label(
                                                RichText::new("PHOINEX ACTIONS")
                                                    .small()
                                                    .strong()
                                                    .color(gold),
                                            );
                                            for (section, label) in [
                                                (Section::Home, "Launchpad"),
                                                (Section::Profiles, "Games"),
                                                (Section::Accounts, "Players"),
                                                (Section::Communities, "Communities"),
                                                (Section::Marketplace, "Marketplace"),
                                                (Section::Chat, "Chat"),
                                                (Section::Monitor, "Process monitor"),
                                                (Section::Modules, "Feature library"),
                                                (Section::Configuration, "Configurations"),
                                                (Section::Screenshots, "Screenshot Vault"),
                                                (Section::Diagnostics, "Diagnostics"),
                                                (Section::Settings, "Settings"),
                                            ] {
                                                if actions.button(label).clicked() {
                                                    self.section = section;
                                                    self.selected_game_id = None;
                                                    self.quick_actions_open = false;
                                                }
                                            }
                                        });
                                        actions.label(
                                            RichText::new("Shortcuts only navigate Phoinex pages. No gameplay input or background macros are sent to Roblox.")
                                                .small()
                                                .color(muted),
                                        );
                                    });
                            }

                            if self.section != Section::Home {
                                content.add_space(15.0);
                                content.label(
                                    RichText::new(self.section.title())
                                        .size(25.0)
                                        .strong()
                                        .color(text),
                                );
                            } else {
                                content.add_space(14.0);
                            }

                            let query = self.search_query.trim().to_ascii_lowercase();
                            egui::ScrollArea::vertical()
                                .auto_shrink([false, false])
                                .show(content, |body| {
                                    if !query.is_empty() {
                                        self.render_local_search(body, &query);
                                    } else {
                                        match self.section {
                                            Section::Home => self.render_home(body),
                                            Section::Accounts => self.render_accounts(body),
                                            Section::Modules => self.render_modules(body),
                                            Section::Profiles => self.render_profiles(body),
                                            Section::Configuration => {
                                                self.render_configuration(body)
                                            }
                                            Section::Screenshots => {
                                                self.render_screenshots(body)
                                            }
                                            Section::Diagnostics => {
                                                self.render_diagnostics(body)
                                            }
                                            Section::Settings => self.render_settings(body),
                                            Section::Communities => {
                                                self.render_communities(body)
                                            }
                                            Section::Marketplace => {
                                                self.render_marketplace(body)
                                            }
                                            Section::Chat => self.render_chat(body),
                                            #[cfg(windows)]
                                            Section::Monitor => {
                                                self.render_process_monitor(body)
                                            }
                                            #[cfg(not(windows))]
                                            Section::Monitor => empty_panel(
                                                body,
                                                "Process monitor",
                                                "Available in Windows x64 builds only.",
                                            ),
                                        }
                                    }
                                });

                            content.add_space(10.0);
                            content.separator();
                            content.horizontal_wrapped(|footer| {
                                let status_color = if self.status_is_error { red } else { gold };
                                footer.label(
                                    RichText::new(&self.status)
                                        .small()
                                        .color(status_color),
                                );
                                footer.with_layout(
                                    egui::Layout::right_to_left(Align::Center),
                                    |footer| {
                                        footer.label(
                                            RichText::new("ROBLOX CLIENT REMAINS UNMODIFIED")
                                                .monospace()
                                                .small()
                                                .color(muted),
                                        );
                                    },
                                );
                            });
                            content.add_space(8.0);
                        },
                    );
                });
            });

        if let Some(started) = self.toast_at {
            let remaining = Duration::from_secs(4).saturating_sub(started.elapsed());
            if remaining.is_zero() {
                self.toast_at = None;
            } else {
                let message = self.status.clone();
                let is_error = self.status_is_error;
                let accent = if is_error { red } else { gold };
                egui::Area::new(egui::Id::new("phoinex-local-toast"))
                    .anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-20.0, -18.0))
                    .order(egui::Order::Foreground)
                    .interactable(false)
                    .show(ui.ctx(), |toast_ui| {
                        egui::Frame::new()
                            .fill(panel)
                            .stroke(Stroke::new(1.0, accent))
                            .corner_radius(egui::CornerRadius::same(9))
                            .inner_margin(12.0)
                            .show(toast_ui, |toast_ui| {
                                toast_ui.label(
                                    RichText::new(if is_error {
                                        "ACTION NEEDS ATTENTION"
                                    } else {
                                        "PHOINEX"
                                    })
                                    .small()
                                    .strong()
                                    .color(accent),
                                );
                                toast_ui.label(RichText::new(message).color(text));
                            });
                    });
                ui.ctx()
                    .request_repaint_after(remaining.min(Duration::from_millis(250)));
            }
        }

        #[cfg(windows)]
        self.render_monitor_hud(ui.ctx());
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let _ = tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::from_default_env())
        .try_init();
    let args = std::env::args().skip(1).collect::<Vec<_>>();

    #[cfg(windows)]
    {
        if args.iter().any(|argument| argument == "--ui") {
            let worker_result = (|| -> Result<(), String> {
                let parent_pid = args
                    .windows(2)
                    .find(|pair| pair[0] == "--parent-pid")
                    .and_then(|pair| pair[1].parse::<u32>().ok())
                    .ok_or_else(|| {
                        "UI worker requires a valid broker parent process ID".to_owned()
                    })?;
                phenoix_win32::broker::validate_ui_parent(parent_pid)
                    .map_err(|error| error.to_string())?;
                let nonce = std::env::var(phenoix_ipc::WORKER_NONCE_ENV)
                    .map_err(|_| "UI worker is missing its broker nonce".to_owned())?;
                phenoix_win32::broker::authenticate_ui_worker(&nonce)
                    .map_err(|error| error.to_string())?;
                run_ui().map_err(|error| error.to_string())
            })();

            if let Err(message) = worker_result {
                // The broker verifies the reporting process is its recorded direct child.
                let _ = phenoix_win32::broker::send_command(BrokerCommand::WorkerFailed {
                    message: message.clone(),
                });
                return Err(Box::new(std::io::Error::other(message)));
            }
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
    let decoded = image::load_from_memory(include_bytes!("../../../assets/brand/phoenix-mark.png"))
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
            .with_title("ROBLOX PHOINEX")
            .with_icon(phenoix_window_icon())
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([1180.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native(
        "ROBLOX PHOINEX",
        options,
        Box::new(|_creation_context| Ok(Box::new(PhoinexApp::new()))),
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

#[cfg(test)]
mod config_share_code_tests {
    use super::*;
    #[test]
    fn share_code_round_trips_feature_json() {
        let config = serde_json::json!({"enabled":true,"target":144});
        let code = encode_config_share_code("frame_pacer", &config).unwrap();
        assert!(code.starts_with(CONFIG_SHARE_CODE_PREFIX));
        let (id, decoded) = decode_config_share_code(&code).unwrap();
        assert_eq!(id, "frame_pacer");
        assert_eq!(decoded, config);
    }
    #[test]
    fn share_code_rejects_unknown_features_and_malformed_input() {
        assert!(encode_config_share_code("unknown_feature", &serde_json::json!({})).is_err());
        assert!(decode_config_share_code("not-a-code").is_err());
        assert!(decode_config_share_code("PHOINEXCFG1:%%%invalid%%%").is_err());
        let code =
            encode_config_share_code("frame_pacer", &serde_json::json!({"enabled":true})).unwrap();
        assert!(decode_config_share_code(&code.replace("PHOINEXCFG1:", "PHOINEXCFG0:")).is_err());
    }
}
