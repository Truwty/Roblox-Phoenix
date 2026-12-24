# Changelog

## 1.2.0

- Rebuild the shared Phoinex UI system with consistent surfaces, spacing, typography and reusable desktop components.
- Replace font-dependent sidebar symbols with vector-drawn navigation icons to prevent missing-glyph boxes.
- Rework the application toolbar to use the full content width and preserve the content viewport at supported window sizes.
- Rebuild Launchpad and both Games views around responsive artwork-first cards with width-calculated columns.
- Replace the full-width wall of Discover category chips with a compact selector while keeping every category supplied by Roblox accessible.
- Keep the Games results area visible while catalogue requests are loading or have no results.
- Load Roblox's actual 16:9 experience thumbnails for catalogue cards, keyed by universe ID, with the official square game icon as a fallback.
- Replace the oversized account hero monogram and rebuild the Feature Library, Communities, Destinations, Settings and Screenshot Vault card layouts.
- Preserve existing account/OAuth, launch, storage, monitoring, configuration and security boundaries.
- Add responsive grid layout tests and update the desktop design, test, build and release documentation.
- Bump the Windows launcher to 1.2.0.

## 1.1.6

- Remove the optional system-wide low-level keyboard hook (Input Guard) from the public Windows build. Phoinex no longer installs a global keyboard hook.
- Replace hover-driven sidebar expansion with a visible, user-controlled collapse toggle; remove decorative particle noise and tighten the dark gold/orange/red application palette.
- Refine shared buttons, metric cards and empty states, and reduce the Launchpad's minimum content width to improve smaller-window layout.
- Bump the Windows launcher release to 1.1.6.


## 1.1.5

- Fix broker IPC response delivery by flushing each named-pipe response before disconnecting, preventing Windows from discarding the unread worker-authentication reply (Win32 233).
- Add a Windows named-pipe regression test that delays the client read and verifies the response is available before the server disconnects.
- Bump the Windows launcher release to 1.1.5.


## 1.1.4

- Recover from a stale tray-only single-instance broker: focus a visible existing dashboard, otherwise request the old broker to exit and acquire the mutex only after it releases ownership.
- Add a bounded hand-off timeout and a visible diagnostic when an older broker cannot shut down safely.
- Keep IPC Focus requests asynchronous on the broker's UI thread so the UI worker can complete its pipe nonce handshake without deadlocking the pipe listener.
- Wait briefly for the broker's hidden message window when an IPC Focus request races with first-instance initialisation.
- Capture the CreateMutexW result before releasing its security descriptor, avoiding a last-error race.
- Centralise the broker/UI worker nonce environment-variable name in the shared IPC crate and add a regression test, fixing the startup failure caused by the previous spelling mismatch.
- Bump the Windows launcher to 1.1.4 and retain the live, read-only Roblox Discover/search catalogue.

## 1.1.3

- Fixed the tray-only startup regression by waiting for the real dashboard window before reporting launch success.
- Require the expected Phoinex window title and process ID before focusing or closing the dashboard worker.
- Forward UI-worker startup failures to the broker and display Windows error dialogs instead of silently leaving the app in the tray.
- Added a bounded 15-second dashboard startup timeout and clean up failed workers so the tray Open action can retry.

## 1.1.2

- Fixed first-launch behaviour: starting RobloxPhoinex.exe now opens the dashboard immediately instead of leaving the user with only a system-tray icon.
- Kept the background single-instance broker and tray menu for subsequent focus/open and Exit actions.
- Added a visible Windows startup error dialog if the broker cannot create the dashboard worker.

## 1.1.1

- Added live public Roblox Discover categories and category-content requests.
- Added Roblox Omni Search with page-token pagination and a clear distinction between catalogue search and local Phoinex search.
- Loaded official experience icons from Roblox's thumbnail APIs and cached image bytes locally for faster repeat visits.
- Added a live Discover row to the Launchpad and save/play actions that use the official Roblox launch broker.
- Kept catalogue traffic read-only and unauthenticated; no Roblox cookies or credentials are requested.

## 1.1.0

- Rebuilt the desktop shell around a compact expandable icon rail and a slim breadcrumb/search/action header.
- Reworked the Launchpad into a two-column dashboard with a branded hero, local library cards, profile summary, real Roblox process-detection status and quick access.
- Added a saved-experience detail view with official Roblox game-page linking, place ID, local selection status and launch controls.
- Applied a consistent black, gold, orange and crimson visual system across reusable components and existing pages.
- Preserved the native Rust/egui architecture, local storage formats, official Roblox launch flow, process-monitor boundaries and existing modules.
- Refreshed README artwork and verification documentation for the new interface.

## 1.0.2

- Added persistent custom community bookmarks for supported public Discord, Yapin and Roblox Communities URLs, with strict HTTPS host/path validation.
- Added recent-launch sorting to Continue Playing; launch timestamps are saved only after the official launch broker accepts the request.
- Added bounded, data-only feature configuration share codes. Codes omit account identifiers; imports load into the editor and pass through existing schema validation before saving.
- Updated release documentation and README hero art to 1.0.2; clarified portable ZIP and standalone executable data-folder behaviour.
- Preserved legacy launch-profile JSON loading, existing local data paths, Roblox integrity boundaries and notification workflows.

## 1.0.1

- Completed Quick Actions coverage and refined shared panel styling.
- Updated native window title and release metadata.

## 1.0.0

- Initial public Windows x64 release of the unofficial native Phoinex companion.
