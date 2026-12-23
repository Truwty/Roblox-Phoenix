# Phoinex UI revamp — implementation audit

**Working branch:** `redesign/complete-ui-revamp`  
**Pull request:** [#11 — Complete Phoinex UI revamp](https://github.com/Truwty/Roblox-Phoenix/pull/11)  
**Base:** `main` (kept unchanged)  
**Release boundary:** this is a draft implementation. Do not merge, tag, publish or distribute a release without separate final approval.

This document records the work delivered against the approved UI-revamp phases and separates code implementation from runtime acceptance. Design-preview SVGs in `assets/readme/` are concept renders, not screenshots from the running Windows executable.

## 1. Architecture and shared component library

**Implemented**

- Moved the screen renderers out of the application entry point and into dedicated files under `crates/phenoix-app/src/screens/`.
- Added `phenoix-ui` as a shared presentation crate; it owns design tokens and reusable egui components rather than application state or platform operations.
- Added shared theme, page headers, section labels, primary/secondary/danger buttons, status badges, surface/metric cards, empty states and a CPU-history chart.
- Kept `#![forbid(unsafe_code)]` in both the app and shared UI crate.
- Added `phenoix-ui` to the application dependency list and updated `Cargo.lock`.

**Acceptance still required**

- Inspect component focus/keyboard behaviour and visible focus states in the running Windows application.
- Review screen-reader and Windows high-contrast behaviour with the actual runtime. Source-level keyboard support and tooltips do not by themselves prove assistive-technology acceptance.

## 2. Application shell and navigation

**Implemented**

- Reorganised the shell into Launchpad, Games, Accounts, Communities and Destinations, with tool destinations for Process Monitor, Feature Library, Configuration, Screenshot Vault, Diagnostics and Settings.
- Added a pinned, explicitly collapsible navigation rail with destination hover labels and an expand/collapse tooltip.
- Added Ctrl+K command palette, Escape dismissal, Quick Actions, official Roblox launch and website shortcuts.
- Global search is local-only, runs on Enter or the Search action, and has an explicit clear action.
- Removed the redundant second heading above each redesigned page header.
- Set the minimum window size to 1024 × 680 logical pixels.

**Acceptance still required**

- Verify keyboard traversal, focus indication, tooltips and dialog focus restoration on Windows.
- Test resizing, scaling and vertical scrolling at the resolutions/scales listed in `TESTING.md`.

## 3. Launchpad and Games

**Implemented**

- Reworked Launchpad around the official Roblox launch action, linked-account/library counts, live public Discover content, saved experiences, account state and Player status.
- Launchpad switches from a two-column view to a single-column layout with compact account/Player status when available content width is below 940 logical pixels.
- Games separates live Discover from My Library.
- Existing official catalogue discovery, pagination, artwork, launch broker, saved-place store and recent-launch behaviour remain in the existing domain path.
- Removing a saved shortcut requires confirmation; the dialog can also be dismissed from its window close control.

**Acceptance still required**

- Verify live Roblox catalogue load/search/pagination and failure states on a running Windows build.
- Verify launch, save, restart persistence and confirmed/cancelled deletion using real public experiences.

## 4. Accounts and OAuth

**Implemented**

- Reworked account identity cards and the official Roblox sign-in call-to-action.
- Account cards asynchronously load public Roblox headshots by user ID, cache textures for the current session and retain initial-letter fallbacks when a headshot is unavailable.
- Makes the distinction between linked Roblox OAuth identity and a local-only label explicit.
- Makes clear that changing the selected Phoinex profile does not switch the separate Roblox Player login.
- Uses wrapping cards/actions for narrower windows.
- Account removal requires confirmation and explains that only the local Phoinex profile and its stored refresh token are removed.

**Compatibility/security boundary**

- Retains the existing OAuth authorization-code flow with PKCE, registered loopback callback, current-user Windows DPAPI token protection and the existing account store.
- The UI does not request Roblox passwords or browser cookies and does not claim to switch the official Player session.

**Acceptance still required**

- Exercise successful OAuth, denial, cancellation, state mismatch, timeout, refresh and unlink cases on Windows.
- Verify that removing a profile does not alter the Roblox account itself or unrelated local profiles.

## 5. Feature Library and Configuration

**Implemented**

- Feature Library is now a catalogue of dedicated workspaces rather than one continuous page of unrelated tools.
- Existing tool implementations are reused; screenshot and diagnostics tools open their dedicated screens.
- Frame Pacer remains explicitly marked planned/specification-only.
- Asset Packs and Modpack Profiles have separate workspace modes.
- Configuration selects from the built-in feature list and exposes controls derived from the checked-in JSON Schemas:
  - booleans as toggles;
  - enums as choices;
  - numeric values with both schema bounds as bounded sliders;
  - unbounded numeric values as numeric inputs;
  - schema constants as locked values;
  - complex/nested structures in Advanced JSON.
- Embedded schemas are parsed once and cached in a process-local `OnceLock`.
- Existing Base → Account → Game inheritance, persistence, share-code limits and schema validation remain the authority.

**Acceptance still required**

- Verify each workspace action against the current Windows executable.
- Test every schema-backed input, boundary value, locked constant, Advanced JSON import and validation failure.
- Verify archive validation, data-only handling, backups and rollback remain intact.

## 6. Process Monitor, Screenshot Vault and Diagnostics

**Implemented**

- Process Monitor presents existing read-only Windows process metrics and a shared CPU-history chart; it does not invent FPS, frame time, in-game ping or AFK state.
- Screenshot Vault provides Grid/List modes, file-name filtering, on-demand preview, Effects and Show actions, relative file age and file-size metadata.
- Screenshot Vault renders no more than 48 entries per page so a 500-file index does not construct 500 cards on every redraw.
- Existing scan/preview safety limits remain: depth 5, 1,000 directories, 10,000 entries, 500 image files, no symlink traversal, selected-root containment, 32 MiB preview file cap and 4,096-pixel dimensions.
- Diagnostics explains included/excluded fields, creates an opt-in local ZIP, shows its path and opens the output folder; it does not upload or send the archive.

**Acceptance still required**

- Compare Monitor values with Windows process tools while the official Roblox Player is running.
- Exercise Screenshot Vault with empty folders, 48+ entries, nested folders, symlinks, out-of-root paths, malformed/oversized images and unavailable files.
- Inspect the actual diagnostics ZIP to confirm redaction before marking the export acceptance test passed.

## 7. Communities, Destinations and Settings

**Implemented**

- Communities uses support cards and public bookmark management.
- Bookmark removal requires an explicit confirmation and removes only the local saved link.
- Destinations consolidates official Roblox Marketplace/catalog, Creator Store, Messages and Communities links.
- Settings groups local app data, screenshot directory, application information, security/privacy statements and keyboard shortcuts.
- The screenshot directory remains a user-entered/pasted path; this UI pass has not added a native folder-picker dialog.

**Acceptance still required**

- Verify bookmark allow-list rules, persistence, cancellation and deletion.
- Confirm each destination opens the official external service.
- Confirm Settings statements match the runtime implementation and that opening paths works on the supported Windows version.

## 8. Interaction, accessibility, responsiveness and performance

**Implemented**

- Shared visual tokens and controls replace repeated screen-specific presentation.
- Navigation, cards and action groups wrap where appropriate; Launchpad has a compact layout at narrower widths.
- Command palette and Quick Actions have keyboard shortcuts and dismissal behaviour.
- Destructive account, bookmark and saved-game actions require confirmation.
- Screenshot Vault uses bounded pages and on-demand preview; Configuration caches embedded schema parsing.
- Local search does not issue a global Roblox player/catalogue query.

**Acceptance still required**

- Complete the Windows manual matrix in `TESTING.md`, including 1024×680, 1280×800, 1440×900 and 1920×1080, plus 100%, 125%, 150% and 200% scaling.
- Inspect keyboard-only operation, focus visibility, long content, minimum-window layout, reduced motion and actual assistive-technology behaviour.
- Capture performance observations from the running application. No performance benchmark is claimed from the design previews.

## 9. Testing, documentation, screenshots and release preparation

**Implemented**

- Updated `README.md`, `DESIGN.md` and `TESTING.md`.
- Added seven authored SVG design previews covering Launchpad, Games, Feature Workspace, Accounts, Process Monitor, Configuration and Screenshot Vault.
- Windows CI is configured for formatting, full workspace tests, Windows x64 release compilation, portable packaging, SHA-256 checksum generation and artifact upload.
- Portable packaging includes README, licence, security/build/design/test documentation, architecture, feature catalogue, contribution guide, UI audit, assets, `portable.flag` and the executable checksum. The latest workflow update adds every Markdown guide linked from the packaged README.

**Verification checkpoint**

- Full Windows x64 CI passed on commit `1317d2b5ded9fabd9704c73be1b4e5fe4c13dc3d` (push run `51281320194` and draft-PR run `51281326247`): pinned toolchain setup, Rust formatting, all workspace tests, release executable build, portable packaging and artifact upload.
- The core UI source checkpoint passed full Windows x64 CI on commit `1317d2b5ded9fabd9704c73be1b4e5fe4c13dc3d` (push run `51281320194` and draft-PR run `51281326247`): pinned toolchain setup, Rust formatting, all workspace tests, release executable build, portable packaging and artifact upload.
- The expanded portable-documentation manifest passed the same full Windows pipeline on commit `b290eb7c3038235e5b5eedbf06eb576c5486f216` (push run `51282912838`): formatting, all workspace tests, release build, packaging and artifact upload.
- That expanded-package run produced the `RobloxPhoinex-windows-x64` Actions artifact (8,303,376 bytes; artifact ID `17641726732`) with outer artifact digest `sha256:a9d861de79aac72464866aec6a5d12a2a8966a1b0a28380c1b5c4f60381867bf`. It includes all README-linked Markdown guides and the full `assets/` tree. It is a CI artifact, not a GitHub release.
- The verified source includes screenshot pagination ownership, schema-bounded numeric controls, stale catalogue-search response rejection, stable egui IDs and Node 24-pinned GitHub Actions. Accounts subsequently gained asynchronous public Roblox headshots with initial-letter fallbacks, removing the previously unused helper warning in principle.
- The current branch head adds the headshot implementation and its documentation after the successful `b290eb7c` package checkpoint. Its own complete Windows CI run still needs to pass before the latest account-avatar change is marked verified. Genuine runtime screenshots and physical Windows desktop acceptance remain outstanding.
- Genuine runtime screenshots and physical Windows desktop acceptance have not been performed. The seven SVGs remain design previews, not runtime captures.

## 10. Release gate

Do not mark this revamp release-ready until all of the following are true:

1. Latest branch head passes `cargo fmt --all -- --check`.
2. Latest branch head passes `cargo test --workspace --locked`.
3. Latest branch head completes `cargo build --release --locked --target x86_64-pc-windows-msvc`.
4. Portable package and SHA-256 checksum are generated and the Actions artifact is uploaded.
5. The artifact is downloaded and checksum-verified.
6. The executable opens its dashboard directly and passes the desktop checks in `TESTING.md`.
7. Genuine screenshots are captured from the running executable at representative screen sizes; SVG concept renders must not be relabelled as runtime captures.
8. Existing account, OAuth, game-launch, storage, monitor, archive and screenshot behaviours pass their compatibility checks.
9. The owner separately approves merge/release.

The draft PR is intentionally not a release. No merge, tag, GitHub release or publication is authorised by this audit.
