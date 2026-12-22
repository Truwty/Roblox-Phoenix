# Built-in feature catalogue

All 12 features are statically registered and have JSON Schema 2020-12 files in schemas/mods/. The schemas are closed objects (additionalProperties=false) with explicit defaults. The current runtime status is summarised below; the detailed sections that follow describe the target behaviour and safety rules, not a claim that all of it is already implemented.

## Current runtime status (read before the design specifications)

The sections below describe target capability and safety boundaries. They are not proof that each full runtime already exists.

| Feature | Current runtime |
|---|---|
| Frame Pacer | Generic local settings only; no ETW telemetry or FPS cap. |
| Phoinex Asset Packs | Unsigned data-only importer with durable write-ahead journal, startup rollback recovery and retained previous-version backups. |
| FFlag Catalogue | User-selected scalar JSON snapshot comparison only. |
| Audio Bus | Active official Roblox Player Core Audio session read/set compiles and passes Windows CI; live mixer-isolation test remains pending. |
| Screenshot Effects | Five non-destructive transforms to new PNG copies. |
| Input Guard | Opt-in low-level hook suppresses only left/right Windows keys while the official Roblox Player is foreground; Windows CI passes. Live focus-loss/cleanup checks remain pending. |
| Activity Sanitiser | Local Discord RPC with the user's public Application ID; full, hide-place-ID and hidden privacy modes; Windows CI passes. Live Discord handshake/clear test pending. |
| Screenshot Vault | Recursive selected-folder image index, depth 5, capped at 500 files/10,000 entries/1,000 directories; canonicalises paths, skips symlinks and external targets. On-demand previews enforce a 32 MiB source-file cap and 4096 × 4096 dimension limits, then downscale to a maximum of 720 × 480. Preview unit tests passed in Windows CI; the interactive folder acceptance test remains manual. |
| Network Helper | Fixed public-host TCP/443 reachability checker. |
| Crash Forensics | Basic opt-in redacted diagnostics ZIP. |
| RAM Parker | Explicit session-only below-normal priority for exact Roblox Player image; restores on normal close and preserves later manual changes. No memory access. Forced termination may require a manual reset. |
| Modpack Profiles | Unsigned JSON-only data archive importer using the same durable install journal and startup recovery. |

The configuration editor supports Base → Account → Game JSON-object merging and data-only feature share codes. A share code contains one feature ID and its JSON object, not account identifiers; importing loads values into the editor and requires saving through schema validation. Before saving a layer it validates the resulting merged configuration against the feature's embedded JSON Schema and safety invariants. Account/Game overrides may be partial; the resolved result must satisfy all required properties. The Communities page supports persistent public Discord, Yapin and Roblox Communities bookmarks with HTTPS destination validation. Saved public experiences are ordered by most recent successful launch. The Audio Bus uses Core Audio session volume for the official Roblox Player; Windows Settings remains a fallback shortcut. Unsigned pack hashes verify file integrity only, not publisher identity.

---



Capability tiers:
- launcher_managed: documented launch orchestration and Phoinex-owned data only.
- external_companion: separate process or documented Windows API; no code runs inside Roblox.
- dev_sandbox_only: disabled by default and only for local Roblox Studio/test scenarios with an explicit warning acknowledgment.

A feature called a "mod" in the UI is a Phoinex feature package. It is not permission to modify Roblox.

## 1. Frame Pacer & FPS Cap Controller

**Tier:** external_companion (read-only telemetry); launcher_managed for saved target preference.

**Config:** schemas/mods/frame_pacer.schema.json. Defaults: target=120, mode=preset, vsync_hint=follow_game_setting, telemetry=true, spike_multiplier=2.0, sample_window=120 frames. Presets: 60, 120, 144, 165, 240, custom and uncapped. Custom is bounded to 30–500 FPS; spike multiplier is 1.25–5.0; sample window is 30–600 frames.

**Execution:** save the user's target preference; show the corresponding official in-game graphics/frame-rate setting instructions; collect read-only presentation timing from Windows ETW/Present telemetry when supported; calculate median frame time over the configured rolling window; mark a spike when a frame exceeds 2× the median. V-Sync remains an official game/driver setting and is never toggled by writing Roblox files or hidden flags. No undocumented FPS unlocker, FFlag, injected limiter, overlay or process hook is permitted. If ETW is unavailable, show "telemetry unavailable" rather than guessing.

**Failure/rollback:** if ETW cannot be started, stop the trace and retain the saved preference. On trace shutdown failure, release the session handle and report a typed diagnostics event. No Roblox state has been changed, so there is no client rollback.

**Resource budget:** under 1 MiB steady state in broker; ETW reader under 1% CPU while visible, 0 while parked. It cannot promise a particular FPS or improve the client's renderer.

**Safety:** target presets are advisory; user applies any supported setting through Roblox's official UI or a supported GPU settings UI.

## 2. Texture & Asset Pack Manager → Phoinex Asset Pack Manager

**Tier:** launcher_managed.

**Config:** schemas/mods/asset_pack_manager.schema.json. Defaults: active_pack="default", verify_sha256=true, retain_backup=true, cache_limit_mib=16. Targets are an enum: phenoix_ui, personal_desktop, exported_screenshots. A pack can never select the Roblox install, game content folders, Roblox caches or client runtime directories.

**Execution:** parse a versioned manifest; reject unknown fields; resolve every path beneath the pack's canonical root; verify each file's SHA-256; stage to a Phoinex-owned temporary directory; create a byte-identical backup of the previous Phoinex theme assets; atomically replace the Phoinex-owned destination; commit the transaction journal. A corrupt file is quarantined under Phoinex data and excluded. Restore copies the backup into a new temp file and atomically replaces the Phoinex-owned destination.

**Failure/rollback:** hash mismatch rejects the entire pack; traversal, reparse-point escape, duplicate case-folded path and file-size overflow reject the archive. If the Nth file fails, rollback every prior Phoinex-owned file in reverse order. On crash, the startup journal restores byte-identical backups.

**Resource budget:** no game-time CPU or FPS cost; import hash work is disk-bound. Thumbnail cache is at most 8 MiB RAM and 16 MiB disk.

**Safety:** this is deliberately not a Roblox texture/asset swapper. Replacing any Roblox image, sound, font, cursor, theme or other app/game asset is out of scope.

## 3. FFlag Preset & Diff Engine → Read-only FFlag Catalogue

**Tier:** launcher_managed, read-only.

**Config:** schemas/mods/fflag_catalog.schema.json. Defaults: mode="read_only", show_unknown=false, compare_source="user_import", writes_to_roblox=false. All four presets (Performance, Competitive, Visuals, Custom) are stored as documentation-only recommendations. The writes_to_roblox field is a const false and cannot be unlocked.

**Execution:** accept only a user-selected JSON snapshot; parse with a streaming reader; validate a size cap; use a typed catalogue for known public/documented values; intern repeated flag names into symbol IDs; compare two user-selected snapshots and display additions/removals/value changes. Unknown names are labelled unknown, not applied. "Factory reset" means clear the Phoinex viewer's imported snapshot, not change Roblox configuration.

**Failure/rollback:** malformed or oversized JSON is rejected without changing the last valid snapshot. Import writes only to the Phoinex data root via atomic replacement. Unknown keys remain data, not instructions.

**Resource budget:** 0 MiB while closed; load the diff index only when the drawer opens; cap imported snapshots at 16 MiB.

**Safety:** no writing FFlags, ClientAppSettings.json, ClientSettings, registry overrides or undocumented Roblox settings. No unlock switch exists.

## 4. Audio Bus & Per-App Mixer Bridge

**Tier:** external_companion.

**Config:** schemas/mods/audio_bus.schema.json. Defaults: enabled=false, duck_on_voice=false, mute_on_focus_loss=false, game_volume=100, companion_volume=100, restore_on_exit=true. Volume values are 0–100; fade duration 0–2000 ms.

**Current runtime:** the Modules page enumerates Core Audio sessions, matches each process ID back to the current user's official RobloxPlayerBeta.exe under Roblox\\Versions\\version-*, and reads or sets that session's simple volume. Every matching active session for Roblox Player is adjusted. The master endpoint volume and other processes are never changed. The operation runs in a dedicated COM-initialised worker thread. The Windows Settings shortcut remains available as a fallback.

**Not implemented:** session notifications, automatic session re-attachment when Roblox starts a new session, per-device profiles and persistence of a preferred volume.

**Failure/rollback:** if the session disappears, stop adjusting it and retain the last user preference. If COM initialisation fails, disable the companion and show the Windows mixer shortcut. Always attempt to restore prior volume during normal teardown.

**Resource budget:** typically below 1 MiB and below 0.2% CPU while observing sessions; no game frame-time work.

**Safety:** no DLL, audio API hook, virtual driver, packet interception or client modification.

## 5. Shader / ReShade Companion → Screenshot Effects Profiles

**Tier:** external_companion.

**Config:** schemas/mods/screenshot_effects.schema.json. Defaults: enabled=false, profile="neutral", output_format="png", quality=90, process_queue_when_game_idle=true. Profiles are neutral, high_contrast, warm, monochrome and custom; strength 0–100.

**Current runtime:** applies Grayscale, Sepia, Warm, Cool or High Contrast to a user-selected PNG/JPEG/WEBP/BMP/GIF image and writes a new PNG in Phoinex-owned processed-screenshots storage. Alpha is preserved and the source is never overwritten. Effect-specific before/after panes and output metadata are not implemented; Screenshot Vault has a separate on-demand preview.

**Failure/rollback:** invalid image or unsupported pixel format leaves the source untouched. A partial output is written to a temp file and deleted if conversion fails. Output quota and free disk space are checked before processing.

**Resource budget:** no game-time cost; conversion runs below normal priority and pauses while the game is active unless the user explicitly chooses otherwise.

**Safety:** no ReShade injection, DLL loading, overlay, swapchain interception, shader replacement or game-frame post-processing. This replacement feature cannot be enabled against the Roblox process.

## 6. Input & Polling Rate Guard

**Tier:** external_companion; disabled by default.

**Config:** schemas/mods/input_guard.schema.json. Defaults: enabled=false, suppress_windows_key=false, foreground_scope_only=true, acknowledge_accessibility_warning=false. If enabled, foreground_scope_only must be true and warning acknowledgment must be true. Only LWIN and RWIN can be suppressed. No key history is recorded.

**Execution:** register a low-level Windows keyboard hook only after explicit opt-in; immediately check the foreground HWND and owning PID against the observed Roblox process; return without inspecting any other key; suppress only LWIN/RWIN while Roblox is foreground; unhook immediately on focus loss, process exit, disable or broker shutdown. Mouse polling rate is advisory only; the app does not alter device firmware or drivers.

**Failure/rollback:** hook installation failure leaves the feature disabled. A watchdog timeout, broker shutdown or focus uncertainty triggers immediate unhook. No global keyboard capture or buffer is retained.

**Resource budget:** negligible when disabled; target below 0.1% CPU and no measurable added input latency when active. Must be measured on Windows 10/11 before release.

**Safety:** this is an OS accessibility shortcut guard, not an API hook into Roblox. It is optional and user-controlled. If Windows input safety cannot be proven for the current session, it fails closed (disabled).

## 7. Discord / Activity Presence Sanitiser

**Tier:** external_companion.

**Config:** schemas/mods/presence_sanitiser.schema.json. Defaults: enabled=false, privacy="full", show_place_name=true, show_place_id=false, show_account_username=false. Privacy modes: full, hide_place_id, hidden. Server/private-server links are never supported.

**Current runtime:** the Modules page connects to the local Discord IPC named pipe using the user's own public Discord Application ID. Basic Rich Presence uses the documented `SET_ACTIVITY` flow and explicitly sets activity type Playing. It does not request an OAuth token or Discord credentials. The activity label is user-supplied; place ID and account username are included only when their individual toggles allow it and the privacy mode does not mask them. URL-like/private-server-like text is rejected; no server/private-server URL or query string is collected, serialised or transmitted. The IPC session is cleared on disable or UI close.

**Verification pending:** live Discord desktop handshake/clear test; the Windows x64 workspace test build passes.

**Failure/rollback:** if Discord is unavailable, show disconnected state and retry only on user action or a bounded backoff. Invalid IPC frames are discarded. Clearing presence is attempted on shutdown.

**Resource budget:** under 1 MiB steady state; negligible CPU except when presence changes.

**Safety:** no Discord token scraping, self-bot, Roblox cookie use, private-server-code exposure or client injection.

## 8. Screenshot & Clip Vault

**Tier:** external_companion.

**Config:** schemas/mods/screenshot_vault.schema.json. Defaults: enabled=false, compression="lossless_webp", max_age_days=90, max_storage_gib=5, run_queue_when_game_idle=true. Age range 1–3650 days; storage cap 1–100 GiB.

**Current runtime:** recursively indexes up to 500 supported image files in one user-selected directory and can reveal them in Explorer. The selected path is persisted. A user-requested preview revalidates canonical path containment, rejects sources over 32 MiB or 4096 × 4096 pixels, decodes only after the user clicks **Preview**, and displays a downscaled image up to 720 × 480 without altering the source. ReadDirectoryChangesW watch mode, a thumbnail grid, compression and pruning are not implemented.

**Failure/rollback:** ignore partial/temp files; if compression fails retain the original and mark the item failed; never prune while an export is active; prune in a reversible trash/quarantine stage before final deletion.

**Resource budget:** watcher near-zero CPU; compression can be CPU-heavy but is throttled and paused during gameplay by default. Disk cap is user-configurable.

**Safety:** read/write only to selected user directories. No screenshot capture from game memory and no hidden recording.

## 9. Network & Server Hopping Helper

**Tier:** launcher_managed for bookmarks; external_companion for on-demand diagnostics.

**Config:** schemas/mods/network_helper.schema.json. Defaults: probes_enabled=false, probe_count=3, timeout_ms=1500, reconnect_backoff_seconds=[1,2,4,8,16], allow_user_bookmarks=true. Probe count 1–5; timeout 250–5000 ms; backoff values bounded to 1–60 seconds.

**Execution:** probe only a fixed allowlist of public Roblox hostnames or user-approved public endpoints using TCP connect timing; do not enumerate game servers or inspect private client traffic. Store user-pasted public place/private-server URLs; protect private server link codes using current-user DPAPI. Launch bookmarks through the official Roblox browser/protocol flow after user confirmation.

**Failure/rollback:** DNS failure, timeout or rate limiting produces an unavailable sample, not a fake ping. Retry uses bounded exponential backoff. Corrupt bookmark records are quarantined; failed DPAPI decrypt never falls back to plaintext.

**Resource budget:** no background probing by default; on-demand probe work is tiny and short-lived. No polling while parked.

**Safety:** no server discovery, matchmaking API abuse, private API endpoint scraping, teleport automation, JobId extraction or automatic hopping loops. "Hopping" means opening a user-supplied official link.

## 10. Crash & Log Forensics Collector

**Tier:** launcher_managed.

**Config:** schemas/mods/crash_forensics.schema.json. Defaults: enabled=true, export_requires_confirmation=true, max_log_mib=32, include_client_logs=false, redact_paths=true, redact_usernames=true. Each log file is capped at 32 MiB; total archive cap is 100 MiB.

**Execution:** keep a fixed-size in-memory ring for Phoinex logs; read client logs only when the user opts in and selects the file; classify generic outcomes such as OOM, GPU device lost, network disconnect, clean exit and unknown client exit; redact tokens, cookies, paths, usernames and user-supplied identifiers before writing any export; create ZIP entries with generic names, not original paths. Do not inspect anti-cheat internals or generate detection fingerprints.

**Failure/rollback:** skip unreadable files; abort archive if redaction fails; write to temp ZIP, scan it, then atomically rename to final export. Remove temp material on failure.

**Resource budget:** no client log polling; ring buffer is 256 KiB. Export is a short CPU/disk burst only after explicit user action.

**Safety:** read-only collection; user confirmation before including Roblox logs; do not collect HWIDs, cookies, credentials or memory dumps.

## 11. RAM Parker / Process Priority Manager

**Tier:** external_companion.

**Config:** schemas/mods/ram_manager.schema.json. Defaults: mode="default", game_priority="unchanged", trim_broker_on_park=true, affinity="advisory_only". Permitted game priority values are unchanged or below_normal; above_normal/high/realtime are rejected. Affinity choices are recommendations only.

**Current runtime:** the Modules page has an explicit opt-in action that enumerates the exact RobloxPlayerBeta.exe image, re-checks the full path after opening each PID, and lowers only that process to BELOW_NORMAL_PRIORITY_CLASS. It requests only PROCESS_QUERY_LIMITED_INFORMATION and PROCESS_SET_INFORMATION. The previous class is restored by the button or on normal Phoinex shutdown, but only if the current value is still the one Phoinex set. A forced Phoinex termination cannot run the cleanup; use Task Manager to restore the class in that unusual case.

**Phoinex 1.0 process monitor:** the separate Process Monitor page samples CPU time, working set, private bytes, uptime and foreground ownership using read-only Windows APIs and limited query rights. It does not inspect process memory. The detached HUD displays the same available metrics. FPS, frametime and in-game server ping remain unavailable. Job Object limits, broker working-set trimming and automatic priority restoration after forced termination are not implemented.

**Failure/rollback:** OpenProcess denial or pre-existing job constraints leave the game untouched. If priority restore fails, record a warning and tell the user how to restore it in Task Manager. Do not retry repeatedly.

**Resource budget:** negligible; no FPS improvement is promised. Lowering game priority can reduce responsiveness, so the default is unchanged.

**Safety:** no HIGH/REALTIME priority, no OS/audio/input starvation, no process suspension, no memory cleaning, no forced affinity, no DLL/driver and no writes to Roblox memory.

## 12. Modpack Profiles & Dependency Resolver

**Tier:** launcher_managed.

**Config:** schemas/modpack_profiles.schema.json. Defaults: active_pack="default", verify_sha256=true, max_archive_mib=16, max_entries=128, executable payloads=false. Inheritance is base → account → game, with later layers overriding only schema-approved Phoinex keys.

**Current runtime:** unsigned JSON-only profile and theme archives can be installed by the bounded data-only importer. The importer verifies SHA-256 against the manifest, but does not verify publisher signatures or establish who created the archive. Ed25519 publisher signing, dependency resolution and conflict UI are not implemented. Directory installation, previous-version restore and interrupted-swap recovery use the durable transaction journal. Retained backups remain visible after restart and are revalidated before restoring.

**Failure/rollback:** invalid SHA-256, oversized entries, unsupported or executable file types, duplicate paths, ZIP symlinks and path traversal reject the entire archive. Replacing a pack retains the previous directory as a backup. Dependency resolution and conflict activation are not implemented.

**Resource budget:** zero game-time work; archive verification is import-time CPU and disk work. In-memory dependency graph is bounded by 10,000 entries.

**Safety:** ZIP contains data only. No DLL, EXE, scripts, plugins, Lua injection, Roblox files or external executable payloads. SHA-256 confirms the payload matches its manifest, not that the package is trusted. The UI identifies every import as unsigned.

## Resource and impact summary

The resource values above are targets to verify, not vendor guarantees. External companions pause when disabled, when the game is not present, or when the UI is parked unless the user has explicitly enabled a background task. No feature may trade client integrity or OS responsiveness for an FPS number.
