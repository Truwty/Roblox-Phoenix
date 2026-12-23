# Verification suite

## Release verification status

### 1.1.5 named-pipe response delivery

1. Run the Windows broker test `response_is_read_before_the_server_disconnects`. It creates a real local named pipe, delays the client read, and verifies the reply is fully received before the server disconnects.
2. On Windows 10/11 x64, launch `RobloxPhoinex.exe` from a clean start. Confirm the UI worker completes its broker nonce handshake and the dashboard window appears without a tray click.
3. Close and relaunch the dashboard several times, then test tray Open and a second-process Focus request. Confirm every request receives its broker reply and no startup dialog reports Win32 233.
4. Repeat after closing the tray broker and after a stale tray-only broker recovery. Confirm the server remains responsive and the worker is not left stranded in the tray.


### 1.1.4 stale tray-broker upgrade recovery

1. Verify the broker and UI worker both use the shared PHOINEX_WORKER_NONCE constant, then start a 1.1.2 or 1.1.3 build and leave its tray broker resident. Close its dashboard so only the tray icon remains.
2. Launch the 1.1.4 executable. Confirm it first requests Open/Focus from the existing broker, then waits for a dashboard window. If the old broker cannot display one, confirm it receives Exit and releases the single-instance mutex.
3. Confirm IPC Focus returns without blocking the pipe listener, allowing the UI worker to authenticate its one-time nonce; then confirm 1.1.4 opens its dashboard and a second launch focuses the already-visible dashboard without creating another broker.
4. Repeat with two launches racing during initial broker-window creation, and with the old broker responding slowly, failing its pipe, and exiting unexpectedly. The new launch must either acquire the released mutex or show a visible timeout/error; it must never silently return to the system tray.
5. Confirm tray Open, Park, and Exit still behave correctly after recovery, and that only the current broker owns the tray icon.

The automated unit test covers mutex wait-result interpretation. Windows CI covers compilation and crate tests; process hand-off, visible-window enumeration, tray behaviour and upgrade recovery remain manual desktop acceptance tests.

### 1.1.3 dashboard-worker startup handshake

On a clean Windows 10/11 x64 login, run RobloxPhoinex.exe. The broker must not report success merely because CreateProcess returned a child handle: it must wait until a visible top-level window owned by the child process has the exact title ROBLOX PHOINEX, then restore and foreground that window. The dashboard must appear without touching the tray. Launch the executable again and confirm the existing dashboard is focused.

Inject or simulate worker failures at parent-PID validation, nonce authentication and eframe initialisation. The child must report its failure to the broker when the protected pipe is available; the broker must show a diagnostic dialog and must not remain silently resident with only a tray icon. If the worker stays alive but never creates the dashboard window, the broker must time out after 15 seconds, terminate that worker and report the timeout. Repeat Open from the tray after a failed start and confirm it can retry cleanly.


### 1.1.2 first-launch regression

On a clean Windows login, run RobloxPhoinex.exe once. The main Phoinex dashboard must appear without clicking the notification-area icon. The tray icon must remain present while the dashboard is open. Launch the executable a second time; it must focus the existing dashboard instead of creating another broker or UI window. Close the dashboard and use the tray Open Phoniex command; the dashboard must return. Use tray Exit and confirm both the UI worker and broker terminate. If the broker cannot create the UI worker, a visible error dialog must appear instead of silently leaving only a tray icon.


### 1.1.0 baseline

Windows CI can validate formatting, workspace tests, the release build and portable packaging. It cannot prove behaviour on a physical desktop with Roblox and Discord running.

The 1.1.0 interface update adds a compact navigation rail, breadcrumb/search header, two-column Launchpad, saved-experience cards and a local game-detail view. Manual visual acceptance should cover 1180×760, 1440×900 and 1920×1080 window sizes, collapsed/expanded navigation, empty and populated libraries, long game names, keyboard focus, hover states and scrolling. Confirm that every launch still uses the official Roblox launch broker and game-page links open the official Roblox website.

### 1.1.1 live Roblox catalogue

The 1.1.1 catalogue update adds public Roblox Discover categories, get-sort-content category loading, Omni Search with page tokens, official game/place icon downloads and a local image cache. A live-network acceptance pass must verify Discover loads without a Roblox login, changing category replaces results, search and pagination return real Roblox experiences, official thumbnails render, cached icons display after restart, and launching/saving still uses public root place IDs. Test an offline start and a Roblox rate-limit/API error; Phoinex must keep the UI responsive and show an error rather than freezing. These network checks are manual and are not covered by a green offline CI run.

| Area | Automated coverage | Still requires a real Windows session |
|---|---|---|
| Recent launch history | Legacy-file compatibility and ordering unit tests | Launch two saved places and confirm Continue Playing updates after successful broker launch and restart |
| Community bookmarks | URL allow-list, persistence and deletion unit tests | Add supported Discord/Yapin/Roblox links, restart, open and remove bookmarks |
| Configuration share codes | Bounded encode/decode and malformed-code tests | Transfer code to another install, load into editor, save and verify schema validation |
| Process monitor and HUD | Compile plus process identity/metric helper tests | Compare values with Task Manager, test second display, focus and independent HUD close |
| Roblox audio | Windows compilation and API-level tests | Verify only Roblox's Core Audio session changes; other apps and master volume remain untouched |
| Input Guard / RAM Parker | Unit/static coverage for identity and cleanup policy | Test focus transitions, restore behaviour and normal shutdown |
| Memory / broker lifecycle | Transaction and helper tests | Run the 50-cycle soak and crash-recovery sequence on physical hardware |

Do not mark a live desktop test passed from a green GitHub Actions run alone. Record Windows version, Phoinex build, Roblox build and actual result for each manual test.


The repository currently has unit coverage for local storage, data-pack validation, journal recovery, priority target matching and diagnostics redaction. The Windows live-process transition, broker/UI lifecycle and 50-cycle memory soak remain separate acceptance tests; a green unit-test run alone does not make this production-ready.

## Test A — 50-cycle memory soak

Run on physical Windows 10 and Windows 11 x64 machines, both after a clean boot and after a warm-up. Launch the broker, open the UI worker, park it, and repeat 50 times. The harness must sample PROCESS_MEMORY_COUNTERS_EX with GetProcessMemoryInfo after each state settles.

Acceptance:
- UI open combined broker + UI worker working set <60 MiB;
- parked broker working set <20 MiB;
- parked UI worker process has exited and no GL context/window survives;
- private bytes show no monotonic leak: median of cycles 41–50 may not exceed median of cycles 1–10 by more than 1 MiB;
- regression slope across 50 samples <=0.02 MiB/cycle;
- thumbnail decoded bytes never exceed 8 MiB and disk cache never exceeds 16 MiB.

The script scripts/memory-soak.ps1 invokes the test-only CLI contract. The broker must refuse this CLI in official production mode unless the build has the test-harness feature compiled in.

## Test B — atomic rollback after feature 3 fails

Use a temporary Phoinex-owned directory containing a byte-known baseline file. A fake feature 1 changes the file and registers an undo closure. Feature 2 changes a second file and registers its undo closure. Feature 3 injects a deterministic error after preparation begins. The transaction drops its DropGuard; assert both files are byte-identical to their pre-transaction SHA-256 hashes and that the journal is marked rolled back.

The integration test in crates/phenoix-launch/tests/atomic_rollback.rs exercises the reverse-order rollback primitive. A separate Windows crash-injection test must terminate the broker after the journal flush and confirm startup recovery restores the same hashes.

## Test C — reversible Roblox process priority

On Windows, test with no Roblox Player running, then with the official RobloxPlayerBeta.exe running. The button must report no running client in the first case. In the second case, opt in, verify the process priority becomes BELOW_NORMAL, restore it, and verify its previous class returns. Change the priority manually after Phoinex lowers it; the restore action must leave that manual value untouched. Closing Phoinex normally must also restore any still-managed process. Do not test against a non-Roblox executable renamed to resemble the client.

The unit tests cover the exact RobloxPlayerBeta.exe filename and require its parent directory to be a version-* folder directly beneath the current user's %LOCALAPPDATA%\\Roblox\\Versions path. The live process transition remains a manual Windows acceptance test; forced termination cannot run Rust Drop cleanup.

## Test D — Core Audio session isolation

On Windows, start Roblox Player and at least one unrelated audio application. Use Read current volume and Apply to Roblox. Confirm the Roblox session volume changes, the unrelated application's session volume remains unchanged, and the system master volume remains unchanged. Repeat with Roblox closed; the UI must report that no Roblox audio session is active rather than changing another session. The session enumerator is a snapshot, so read/apply again after Roblox creates a new audio session.

## Test E — Input Guard foreground scope

On a Windows 10/11 test machine, enable Input Guard, then test LWIN/RWIN while the official Roblox Player owns the foreground. Both keys should be suppressed only in that case. Switch to Explorer, a browser and another application; both keys must work normally. Verify Tab, Escape, Alt, letter keys, key combinations and normal typing are never suppressed. Disable Input Guard, verify the hook is removed immediately, then close the UI while enabled and confirm Windows keys work normally. Test with a non-Roblox process whose filename is renamed to RobloxPlayerBeta.exe; it must not trigger suppression.

## Test F — secret and diagnostic ZIP redaction

Feed synthetic values through the redaction pipeline:
- auth-cookie-shaped value: SYNTHETIC_ROBLOSECURITY_COOKIE_01;
- user path: C:\Users\SyntheticUser\AppData\Local\RobloxPhoinex;
- hardware-like value: SYNTHETIC-HWID-001122334455;
- bearer/access token marker and private-server link code.

Export a ZIP. Inspect every entry's name and decompressed bytes, then scan the ZIP byte stream as an additional check where stored entries are used. Assert that no synthetic value appears in the in-memory log buffer, manifest, ZIP filenames or ZIP contents. Do not use real user credentials or real HWIDs.

## Test K — Community bookmarks and recent launch ordering

- Add a Discord invite, Yapin invite and Roblox Communities URL; restart Phoinex and confirm all bookmarks persist.
- Confirm HTTP, arbitrary hosts, URL credentials, custom ports, query strings, fragments and Roblox game/private-server URLs are rejected.
- Open each saved link and confirm it is passed to the default browser; remove one and restart to confirm deletion persists.
- Launch two saved public experiences through the official broker. Confirm the last successful launch sorts first in Continue Playing after the UI refreshes and after restart.
- Open a legacy launch-profiles.json without the new last-launched field; confirm it loads and never-launched entries remain ordered by creation time.

## Test L — Feature configuration share codes

- Generate a code for a known feature from a valid JSON object; confirm it contains only the feature ID and JSON, with no account identifiers.
- Load the code into a second Phoinex install. Confirm feature ID and JSON populate the editor without automatically saving.
- Save the imported layer and confirm embedded schema validation accepts valid settings and rejects invalid fields or values.
- Reject malformed base64url, unknown feature IDs, unsupported format versions, non-object JSON and payloads above 64 KiB.

## Unit tests and static checks

The Windows x64 GitHub Actions workflow runs on pushes to `main` and pull requests targeting `main`:
- `cargo fmt --all -- --check`;
- `cargo test --workspace --locked` (unit and integration tests, including schema, archive-path, hash, updater-policy, IPC, screenshot-index and bounded-preview checks);
- `cargo build --release --locked --target x86_64-pc-windows-msvc`;
- copies the README's brand and preview assets into the distribution so its relative image links work offline; creates an unsigned portable ZIP with `portable.flag` and a SHA-256 checksum file, then uploads the package as a 14-day workflow artifact.

The current workflow does **not** run Clippy, a fuzz/property-test harness, or the live Windows acceptance tests below. Those remain separate verification work.

Do not mark Test A or the end-to-end Test C as passed until the actual broker, window worker, Win32 sampler and ZIP exporter exist and the test has run on Windows hardware. Unit tests of helper functions are not a substitute for the soak test.


## Test H — Pack previous-version restore

Install version A of a test theme/profile, then install version B with the same pack ID. Use **Restore previous pack version** or select A under **Saved Previous Versions** and confirm A is active again. Restart Phoinex before restoring once and confirm the backup is still listed. Restore once more and confirm B returns. Corrupt a file in the backup before restoring; the operation must reject it and leave the currently installed version byte-identical. Try a backup path outside the pack area and a symlink/junction; both must be rejected.

## Test I — Screenshot Vault recursive safety

Create a selected screenshot folder containing images at the root and in nested subfolders, plus non-image files. Scan and confirm supported images from subfolders appear while non-images do not. Create a symlink/junction pointing to a folder outside the selected root and confirm its files are not indexed. Create a deep directory tree and confirm scanning stops at depth 5. Add more than 500 images and confirm the UI reports truncation and returns at most 500. Click **Preview** on a 1440 × 960 PNG and confirm the preview is downscaled to 720 × 480 while the original file hash stays unchanged. Confirm a preview outside the selected root, a file larger than 32 MiB and an image above 4096 × 4096 are rejected. Use **Use for effects** and confirm the Modules page opens with that image path selected. Confirm that original images are never modified.

## Test G — Discord Presence Sanitiser

On Windows, start the official Discord desktop app and create or select a Discord developer application. Enter its numeric Application ID in Activity Sanitiser, connect, and confirm the Rich Presence appears. This is still a manual integration check; passing CI does not prove the user's local Discord instance accepted the activity. Try all three privacy modes: Hidden must clear activity; Hide place ID must omit the ID even when its toggle is on; Full must still never emit any URL or private-server query. Confirm username is absent unless explicitly enabled. Close Phoinex while connected and confirm the RPC activity is cleared. Then close Discord and verify Phoinex reports a disconnected/error state without hanging the UI.


## Test J — Phoinex 1.0.2 process monitor and detached HUD

On Windows 10/11 x64, launch the official Roblox Player and verify that the Process Monitor identifies only the exact executable under the current user's canonical Roblox Versions version-* directory. Compare working-set and private-byte readings with Task Manager; verify uptime advances and CPU percentage is derived from successive process-time samples. Confirm the foreground indicator follows the Player window. Use Focus to request foreground focus and confirm no input is injected. Mute and restore audio while another application is playing; confirm only the Roblox session changes. Drag the detached HUD to a second monitor, unplug/reconnect that display, and close the HUD independently. Confirm FPS, frametime, in-game ping and AFK remain shown as unavailable. This is a manual acceptance test and is not considered passed merely because CI compiles the code.
