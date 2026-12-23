# Verification suite

## Phoinex 1.2.0 UI overhaul acceptance

The second UI overhaul is developed on `redesign/phoinex-ui-overhaul`. The branch is kept separate from `main` until formatting, tests, Windows build and review are complete. A green CI run does not by itself prove visual acceptance on a physical Windows desktop.

### Automated verification

For every revision, run:

```powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Clippy is an additional quality gate for the redesign. If an existing warning prevents a clean strict run, record it and fix only issues in scope rather than hiding diagnostics.


### 1.2.0 shell, responsive grid and visual regression

1. Confirm every navigation item uses a vector icon and no sidebar item displays a missing-glyph box.
2. Confirm the toolbar spans the full content area and search, command palette, quick actions and account shortcut wrap without clipping.
3. Confirm the page scroll viewport never grows wider than its allocated content area.
4. Resize Games through narrow, medium and wide layouts. Verify the catalogue card column count changes with available width and every card stays within the viewport.
5. Confirm catalogue artwork frames are 16:9 and fit the card width without stretching or cropping essential content.
6. Open Discover while the request is pending. Confirm a persistent loading panel is visible while there are no results.
7. Switch between Discover and My Library. Confirm category selection, search results and library controls remain functional.
8. Confirm every Roblox Discover category returned by the API remains available through the compact category selector.
9. Confirm Launchpad trending and saved-game cards use the same responsive sizing rules.
10. Confirm the Accounts hero uses the Phoinex brand mark rather than a large decorative letter.
11. Confirm Feature Library, Communities, Destinations and Screenshot Vault grids wrap at the actual content width without horizontal clipping.
12. Confirm Settings, Diagnostics and Configuration remain usable at the minimum supported window width.
13. Confirm long titles, creator names, local paths and translated game names wrap without overlapping controls.
14. Capture genuine screenshots of Launchpad, Games Discover, My Library, Accounts, Feature Library, Process Monitor, Configuration, Screenshot Vault, Communities, Destinations, Diagnostics and Settings from the running Windows executable.
15. Test 1024×680, 1280×800, 1444×918 and 1920×1080 at 100%, 125%, 150% and 200% Windows scaling where the display supports them.
16. Record the actual result for every run. SVG previews do not count as runtime screenshots.

### 1.2.0 data and script integrity

1. Verify every displayed player count, creator name and experience title comes from the Roblox public catalogue response.
2. Verify no placeholder artwork or empty state is labelled as official Roblox content.
3. Confirm OAuth, account stores, game launch, profile JSON, configuration schema, backup/rollback, screenshots, diagnostics and process telemetry match the pre-overhaul behaviour.
4. Confirm icon rendering does not require private-use or unsupported Unicode glyphs.

### Shell and navigation

1. Launch the Windows executable and confirm the dashboard opens directly, not only in the system tray.
2. Test the window at 1024×680, 1280×800, 1440×900 and 1920×1080.
3. Test 100%, 125%, 150% and 200% Windows display scaling.
4. Expand and collapse the navigation rail. Confirm every collapsed item has a useful hover tooltip and that the rail never expands merely because the pointer crosses it.
5. Press Ctrl+K. Search for each page and open it. Press Escape and confirm the palette closes.
6. Confirm local search does not unexpectedly replace a page with an empty result state, query Roblox globally or search private data.
7. Navigate by mouse and keyboard. Check visible focus, disabled controls, long labels, window resizing and vertical scrolling.

### Launchpad and Games

1. Confirm Launchpad shows correct saved game/account counts and truthful Roblox Player detection.
2. Confirm Launch Roblox still uses the official launch path.
3. Switch between Discover and My Library. Confirm each view is distinct and selection survives ordinary page redraws.
4. Confirm Discover loads real Roblox categories, keyword results, public counts, official 16:9 experience thumbnails, icon fallback and pagination.
5. Test offline, rate-limited and empty catalogue responses. The UI must remain responsive and explain the failure.
6. Save an experience, restart Phoinex and confirm the library entry persists.
7. Launch a saved experience and confirm recent-launch state is updated only after a successful launch.
8. Delete a saved shortcut. Confirm it is not deleted until the confirmation action is chosen; cancel must preserve it.
9. Test long experience names, unavailable images, empty libraries and many saved experiences.

### Accounts and OAuth

1. Start official Roblox OAuth linking. Confirm the browser/consent flow and the registered `http://localhost:3000/oauth/callback` redirect work.
2. Test successful authorisation, cancellation, denial, callback timeout, state mismatch and token exchange failure.
3. Confirm linked and local-only profiles are visually and semantically distinct.
4. Switch the selected Phoinex profile and confirm no claim is made that the separate Roblox Player session changed.
5. Confirm linked/local account cards display public headshots when available and fall back to initials when offline or when Roblox returns no image. Confirm no OAuth token is passed to the public headshot request.
5. Remove a linked account. Confirm the confirmation dialog explains that only local profile data and the stored refresh token are removed.
6. Cancel removal and confirm the profile and token remain.
7. Verify OAuth refresh-token protection still uses current-user DPAPI and no password, cookie or app secret is requested.

### Feature Library and configuration

1. Confirm Feature Library is a catalogue of cards and no longer renders all utility forms in one continuous page.
2. Open every available feature workspace. Confirm the correct tool is shown and the back action returns to the catalogue.
3. Confirm Screenshot Vault and Crash Forensics open their dedicated screens.
4. Confirm Frame Pacer remains explicitly marked as specification-only.
5. Verify data-pack archive validation, data-only handling, backups and rollback.
6. Verify FFlag snapshot comparison remains read-only.
7. Verify screenshot effects write a new output image and never overwrite the source.
8. Verify Network Helper checks only its documented fixed endpoints; it is not labelled as in-game ping.
9. Verify Audio Bus changes only the Roblox Player Core Audio session.
10. Verify RAM Parker restores the previous priority under its existing safety rules.
11. Verify Activity Sanitiser uses local Discord IPC and never emits server/private-server links.
12. Verify Base → Account → Game configuration inheritance, schema validation, preview, save and bounded share-code import/export.

### Monitor, Screenshot Vault and Diagnostics

1. Compare process CPU, working set, private bytes, uptime and foreground state with Windows tools.
2. Confirm the second-screen HUD can be moved, resized and closed independently.
3. Confirm unavailable FPS, frame time, game ping and AFK values are not fabricated.
4. Scan a user-selected screenshot folder. Confirm recursion, file-count, depth, file-size and pixel limits are respected.
5. Preview and open images. Confirm invalid and oversized files produce clear errors.
6. Confirm diagnostics export requires a user action and review the archive contents for redaction.

### Communities, Destinations and Settings

1. Confirm support destinations and bookmarks persist after restart.
2. Confirm bookmark allow-list validation still rejects unsupported URLs.
3. Attempt to remove a bookmark, cancel, then confirm removal; cancel must preserve the local link and confirm must remove only that bookmark.
3. Confirm Destinations opens only official Roblox Marketplace, Creator Store, Messages and Communities URLs.
4. Confirm no page claims to read or send Roblox messages or handle trades.
5. Verify Settings only exposes controls backed by real functionality.
6. Confirm data and screenshot folders open correctly and screenshot location changes persist after restart.

### Build and packaging

1. Confirm Windows x64 CI passes formatting, workspace tests and release build.
2. Confirm the package contains the executable, README, licence, security/build/design notes, assets, portable flag and SHA-256 checksum.
3. Verify the checksum against the produced executable.
4. Confirm the new README artwork is labelled as a design preview, not a capture from a running executable.
5. Capture genuine screenshots from the running Windows build before marking visual acceptance complete. Do not substitute SVG concept renders for runtime screenshots.

## 1.1.6 visual shell and input-surface review

1. Verify the navigation rail stays pinned while the pointer moves over it; its toggle must be the only way to expand or collapse it.
2. Confirm search, active section, page content and footer do not overlap or force unwanted horizontal scrolling.
3. Confirm the public executable does not import or call SetWindowsHookExW, and the Input Guard module is absent from the Windows build.
4. Verify all existing game discovery, launch, profile, monitor, Discord presence, screenshot, configuration and diagnostic workflows still work.

## 1.1.5 named-pipe response delivery

1. Run the Windows broker test `response_is_read_before_the_server_disconnects`. It creates a real local named pipe, delays the client read, and verifies the reply is fully received before the server disconnects.
2. On Windows 10/11 x64, launch `RobloxPhoinex.exe` from a clean start. Confirm the UI worker completes its broker nonce handshake and the dashboard window appears without a tray click.
3. Close and relaunch the dashboard several times, then test tray Open and a second-process Focus request. Confirm every request receives its broker reply and no startup dialog reports Win32 233.
4. Repeat after closing the tray broker and after a stale tray-only broker recovery. Confirm the server remains responsive and the worker is not left stranded in the tray.

## Live desktop acceptance boundary

GitHub Actions can validate formatting, tests, release compilation and packaging. It cannot prove behaviour on a physical Windows desktop with Roblox and Discord running. Record Windows version, Phoinex build, Roblox build and actual result for each manual desktop test. Never mark a live desktop test passed from a green CI run alone.
