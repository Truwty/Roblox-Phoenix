# Phoinex UI revamp — implementation audit

**Merged branch:** `main`  
**Pull request:** [#11 — Complete Phoinex UI revamp](https://github.com/Truwty/Roblox-Phoenix/pull/11) (merged 23 December 2026)  
**Merge commit:** [`9489b77a8a794f56c35d19134c1268cccacd27ef`](https://github.com/Truwty/Roblox-Phoenix/commit/9489b77a8a794f56c35d19134c1268cccacd27ef)  
**Release boundary:** the implementation is merged and a Windows x64 CI artifact is available. This is not a GitHub Release or a signed installer. The hosted CI runner cannot provide the required OpenGL desktop environment for interactive visual acceptance, so the manual Windows checks and genuine runtime screenshots below remain outstanding.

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

## 9. Testing, documentation, screenshots and build verification

**Implemented**

- Updated `README.md`, `DESIGN.md` and `TESTING.md`.
- Added seven authored SVG design previews covering Launchpad, Games, Feature Workspace, Accounts, Process Monitor, Configuration and Screenshot Vault.
- Windows CI runs formatting, full workspace tests, Windows x64 release compilation, portable packaging, SHA-256 checksum generation and artifact upload.
- Portable packaging includes README, licence, security/build/design/test documentation, architecture, feature catalogue, contribution guide, this UI audit, assets, `portable.flag` and the executable checksum.

**Latest merged-main verification**

- PR [#11](https://github.com/Truwty/Roblox-Phoenix/pull/11) was merged to `main` on 23 December 2026. The merge commit is [`9489b77a8a794f56c35d19134c1268cccacd27ef`](https://github.com/Truwty/Roblox-Phoenix/commit/9489b77a8a794f56c35d19134c1268cccacd27ef).
- Windows x64 CI completed successfully for that exact `main` commit in push run [`51298291507`](https://github.com/Truwty/Roblox-Phoenix/actions/runs/51298291507). Formatting, all workspace tests, release executable build, portable packaging, smoke-test stage and artifact upload all reported success.
- **Smoke-test limitation:** the hosted runner exposed Microsoft GDI Generic OpenGL 1.1. The app uses `egui_glow`, which requires OpenGL 2.0 or newer, so interactive window and focus checks were skipped by the smoke-test. A successful job status does not prove those visual checks passed.
- The merged-main Actions artifact is `RobloxPhoinex-windows-x64` (artifact ID `17648493120`; expiry 6 January 2027). Its outer artifact digest is `sha256:ad87490caefa8c97db2f6626a42eaad062d8ff31d522748189e074f025d04f56`.
- The executable's bundled SHA-256 is `5e038f8286f2f4d6020a3f2a86da4ad05aadf2b491fc70101ca7cc992ab7803a`. The downloaded executable was compared with the package checksum and matched.
- The CI artifact contains the Windows executable and a portable ZIP with the documentation and assets. It is a workflow artifact, not a GitHub Release. No tag, signed installer or public release was created.
- The SVGs in `assets/readme/` remain authored design previews. They must not be described as screenshots captured from the running application.

## 10. Remaining Windows acceptance and release status

**Still required on a normal Windows desktop**

1. Confirm the executable opens the dashboard directly and that tray reopen, close and exit behaviour work.
2. Exercise Roblox OAuth success, denial, cancellation, state mismatch, timeout, refresh and unlink cases.
3. Verify live catalogue search/pagination, saving, launching, restart persistence and confirmed/cancelled deletion using real public experiences.
4. Exercise Feature Library workspaces and schema-backed Configuration controls, including validation failures and Advanced JSON.
5. Compare Process Monitor values with Windows process tools while Roblox Player is running.
6. Test Screenshot Vault limits and failure cases, and inspect a diagnostics ZIP to confirm redaction.
7. Complete the responsive matrix in `TESTING.md` (1024×680, 1280×800, 1440×900 and 1920×1080; 100%, 125%, 150% and 200% scaling).
8. Inspect keyboard-only operation, visible focus, screen-reader and Windows high-contrast behaviour, long content, dialog focus restoration and performance in the actual application.
9. Capture genuine screenshots from the running executable at representative sizes. Do not relabel SVG design previews as runtime captures.

**Current status**

- Source implementation: merged into `main`.
- Automated Windows x64 formatting, workspace tests, release build and portable packaging: passed.
- Downloadable merged-main executable and portable package: produced; executable checksum verified.
- Interactive Windows visual/accessibility acceptance and genuine runtime screenshots: outstanding because the hosted runner lacks a supported OpenGL desktop environment.
- Public GitHub Release/tag and code signing: not created.

The merge and CI build are complete. Do not claim the remaining manual desktop checks have passed until they are performed on a supported Windows machine.

---

# Phoinex 1.2.0 UI overhaul — second implementation record

**Working branch:** `redesign/phoinex-ui-overhaul`  
**Base commit:** `63842f771aec5a86de73319d7e19b6ad3bfc7418`  
**Target:** `main`  
**Release version:** `1.2.0`  
**Status:** implementation in progress; automated and desktop acceptance are not yet claimed as passed.

## Scope and source changes

### Shared design system
- Rebuilt `crates/phenoix-ui/src/components.rs` with vector-drawn navigation icons, shared navigation buttons, responsive column/card-width functions, full-width page headers, shared empty panels and reusable metric/status surfaces.
- Updated `crates/phenoix-ui/src/theme.rs` to use the black/obsidian, gold, orange and crimson palette with consistent control and surface styling.
- Added pure layout tests for column count, card width and invalid width inputs.
- Exported the new presentation helpers through `phenoix-ui` and `phenoix-app`.

### Shell and navigation
- Replaced font-dependent sidebar symbols with vector-drawn icons for all destinations.
- Removed the unsupported command-palette symbol from the toolbar control label.
- Made the toolbar reserve the available content width rather than relying only on the intrinsic width of its children.
- Changed shell surfaces to read from the shared design tokens.

### Launchpad and Games
- Rebuilt Launchpad trending and saved experiences as vertical artwork-first cards whose widths are calculated from the available main-column width.
- Rebuilt Games Discover cards as responsive 16:9 artwork cards with wrapped actions and metadata.
- Replaced the wrapping wall of every Discover category with a compact selector; selection still uses the complete Roblox-supplied category list.
- Added an explicit loading panel when the catalogue contains no results yet, so a pending request no longer leaves the results area blank.
- Rebuilt My Library saved-place cards using the same artwork-first width calculation.

### Accounts and tool screens
- Removed the oversized decorative account letter; the account hero now uses the Phoinex brand mark, with a vector fallback.
- Converted Feature Library to a width-calculated card grid with vector feature icons.
- Converted Communities, Destinations and Screenshot Vault cards to responsive widths and fixed the Screenshot Vault's fixed-width thumbnail overflow.
- Updated Configuration actions to wrap at narrower widths and Diagnostics states to use labels instead of font-dependent status glyphs.
- Updated Settings cards to use the responsive card-width helper.

### Release and documentation
- Bumped workspace package metadata and local lockfile packages to 1.2.0.
- Added the 1.2.0 changelog entry.
- Updated the Windows CI branch trigger and added a strict Clippy step.
- Updated release packaging to include the complete user documentation set.
- Updated README, design, build, test and audit documentation for the second overhaul.


### Final screen and catalogue refinements

- Process Monitor now shows one shared detected-process heading and a count; each process card identifies itself by the real process ID instead of repeating the same section heading.
- Diagnostics' included/excluded information cards now use the responsive grid helper and wrapped status rows.
- Settings' primary application-data and screenshot-storage panels now use responsive widths instead of fixed two-column allocation.
- The Roblox catalogue now loads official 16:9 experience thumbnails from the public multi-get thumbnails endpoint using each response's `universeId`; the official game icon endpoint is retained as a fallback when no thumbnail is available or download fails. A unit test verifies the response is keyed by universe ID rather than the thumbnail asset's target ID.
- Strict Clippy exposed a collapsible nested condition in the existing transaction-journal marker cleanup. The equivalent condition was collapsed without changing the symlink/file checks or deletion rules; the strict Clippy gate remains enabled.

## Remaining verification

- Run formatting, full workspace tests, strict Clippy and Windows x64 release build on the latest branch head.
- Fix all compile, format, unit-test and CI failures before opening the pull request.
- Download and checksum-verify the exact-main build artifact after merge.
- Complete a physical Windows visual pass at the resolutions and scaling factors in `TESTING.md`.
- Capture actual runtime screenshots. The README SVGs must remain labelled as interface previews unless they are replaced by genuine captures.
- Retest Roblox OAuth, catalogue, game launch, profiles, configuration, monitor, screenshot, diagnostics, community and startup/tray behaviour.

No completion, merge or release status is claimed by this audit until those checks have actually passed.
