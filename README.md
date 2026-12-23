<p align="center">
  <img src="assets/brand/phoinex-lockup.svg" width="680" alt="ROBLOX PHOINEX — unofficial Windows companion" />
</p>

<p align="center">
  <img src="assets/readme/hero.svg" width="100%" alt="Phoinex 1.2.0 — native Windows companion" />
</p>

<p align="center">
  <a href="https://github.com/Truwty/Roblox-Phoenix/actions/workflows/windows-ci.yml"><img src="https://github.com/Truwty/Roblox-Phoenix/actions/workflows/windows-ci.yml/badge.svg?branch=main" alt="Windows CI" /></a>
  <img src="https://img.shields.io/badge/version-1.2.0-F6B345?style=flat-square" alt="Version 1.2.0" />
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-3A2920?style=flat-square" alt="Windows 10 and 11 x64" />
  <img src="https://img.shields.io/badge/Rust-Edition%202024-D9381E?style=flat-square" alt="Rust Edition 2024" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-F6B345?style=flat-square" alt="MIT licence" /></a>
</p>

<p align="center">
  <strong>Your Roblox setup. Your Windows tools. One native companion.</strong><br />
  Local profiles · saved experiences · process monitoring · audio controls · screenshots · diagnostics
</p>

<p align="center">
  <a href="#-download-phoinex-120">Download</a> ·
  <a href="#-features">Features</a> ·
  <a href="#-interface-previews">Screens</a> ·
  <a href="#-security--roblox-integrity">Security</a> ·
  <a href="#-support-servers">Support</a> ·
  <a href="#-credits">Credits</a>
</p>

---

## What is Phoinex?

**ROBLOX PHOINEX** is an independent, native Windows companion launcher written in Rust. It puts the parts of your Roblox desktop setup that can be safely managed outside the game into one focused app: official Roblox OAuth account linking, saved public experiences, read-only process telemetry, Windows audio controls, user-selected screenshots, configuration tools and diagnostics.

Phoinex does not replace Roblox. Account identity linking uses Roblox's official OAuth 2.0 flow with PKCE; game execution and messaging remain with Roblox's official client and website. Games discovery reads public Roblox Discover and search data; artwork is loaded from Roblox's public experience-thumbnail service, with the official game-icon endpoint used only as a fallback.

> **Unofficial Windows Companion.** Phoinex is not an executor, cheat, alternative Roblox client, client patcher, injector or Hyperion bypass.

## 🚀 Download Phoinex 1.2.0

The current public release includes a portable Windows x64 ZIP and a standalone executable.

1. Open the [Phoinex v1.2.0 release page](https://github.com/Truwty/Roblox-Phoenix/releases/tag/v1.2.0).
2. Download **RobloxPhoinex-windows-x64.zip** for the complete portable folder, or **RobloxPhoinex.exe** for a standalone run.
3. Extract the full ZIP to a folder you can write to.
4. Run **RobloxPhoinex.exe**. The dashboard opens automatically; the system-tray icon keeps the single-instance broker available for later opens.

The portable ZIP includes the executable, README, licence, security and build documentation, design/architecture/feature/test/contribution/changelog/audit guides, the complete artwork tree, `portable.flag` and SHA-256 checksum. Keep `portable.flag` beside the executable to use the portable data folder. A standalone executable without that flag uses the normal per-user data location. Do not run the executable from inside the ZIP preview.

[Portable ZIP](https://github.com/Truwty/Roblox-Phoenix/releases/download/v1.2.0/RobloxPhoinex-windows-x64.zip) · [Standalone EXE](https://github.com/Truwty/Roblox-Phoenix/releases/download/v1.2.0/RobloxPhoinex.exe) · [SHA-256 list](https://github.com/Truwty/Roblox-Phoenix/releases/download/v1.2.0/SHA256SUMS.txt)

[View all releases](https://github.com/Truwty/Roblox-Phoenix/releases)

## 🖥️ Interface previews

The following are **Phoinex 1.2.0 interface design previews**. They show the intended layout and visual system; they are not photographs or captures from a running Windows executable. Runtime screenshots must be captured from the completed Windows build during desktop acceptance.

<p align="center">
  <img src="assets/readme/redesign-launchpad.svg" width="100%" alt="Phoinex Launchpad redesign preview" />
</p>

<p align="center">
  <img src="assets/readme/redesign-games.svg" width="100%" alt="Phoinex Games Discover redesign preview" />
</p>

<p align="center">
  <img src="assets/readme/redesign-feature-workspace.svg" width="100%" alt="Phoinex dedicated feature workspace redesign preview" />
</p>

<p align="center">
  <img src="assets/readme/redesign-accounts.svg" width="100%" alt="Phoinex Accounts redesign preview" />
</p>

<p align="center">
  <img src="assets/readme/redesign-monitor.svg" width="100%" alt="Phoinex Process Monitor redesign preview" />
</p>

<p align="center">
  <img src="assets/readme/redesign-configuration.svg" width="100%" alt="Phoinex Feature Configuration redesign preview" />
</p>

<p align="center">
  <img src="assets/readme/redesign-screenshot-vault.svg" width="100%" alt="Phoinex Screenshot Vault redesign preview" />
</p>


### 1.2.0 interface update

Phoinex 1.2.0 replaces the previous UI layout with a consistent native desktop design system: vector-drawn navigation icons, a full-width toolbar, responsive artwork-first game cards, compact Roblox Discover category selection, and consistent feature, account and settings workspaces. The interface keeps the black, gold, orange and crimson identity.

The Games page continues to use the public Roblox Discover and search responses. Phoinex does not invent catalogue entries or player counts. The UI shows loading, empty and error states when Roblox has not returned usable results.

## ⚙️ Features

### Launchpad and navigation

- **Launchpad** — open the official Roblox client, open Roblox in your browser, and continue from saved public experiences. The Continue Playing list puts recently launched saved experiences first.
- **Games** — browse Roblox's live public Discover categories, search the public experience catalogue, view Roblox-supplied player counts and official 16:9 experience thumbnails (with a game-icon fallback), and save experiences to a local launch library. Category and keyword-search results come from Roblox; this is not a locally invented or third-party game list. Private-server access codes are not accepted.

Roblox does not expose a single public endpoint that dumps every experience in one request. Phoinex loads the public Discover chart categories and follows their available pages; keyword search uses Roblox's paginated public search results. Hidden, private or otherwise non-public experiences are not included, and search results depend on the query and Roblox's current catalogue response.
- **Accounts** — official Roblox OAuth identity linking, public Roblox headshots, local-only profile labels, profile selection and token refresh/unlink management. A selected Phoinex profile does not switch the separate account used by Roblox Player.
- **Communities** — Phoinex support links, official Roblox Communities and persistent user-managed public bookmarks.
- **Destinations** — a unified set of external links to the official Roblox Marketplace, Creator Store, Messages and Communities. Phoinex does not mirror listings or automate messages.
- **Local search** — searches your saved Phoinex account labels, saved experience names/place IDs and local tool/page names. Global experience search is provided separately by the Games section through Roblox's public search endpoint.
- **Expandable navigation rail** — compact icon rail with explicit expand/collapse control, hover labels and tool destinations.
- **Command palette** — press Ctrl+K to search and open Phoinex pages. Escape closes it.
- **Quick Actions** — shortcuts between Phoinex pages and local actions. It does not simulate Roblox keypresses, macros or gameplay input.

### Roblox Player monitor

When a verified official Roblox Player process is running, the monitor can show:

- Process CPU utilisation derived from Windows process CPU-time samples (normalised to one logical core).
- Working-set memory and private bytes.
- Process uptime.
- Whether the Player process owns the foreground window.
- A short rolling CPU-history sparkline.
- A **Focus Roblox** action that asks Windows to bring the verified Player window forward.
- Roblox-only audio mute / restore through its Windows Core Audio session.
- A detachable native HUD window which can be dragged to another monitor and shows the available CPU, memory, uptime, profile label and foreground state.

Metrics refresh about once per second while the Phoinex window is active. Access is restricted to limited process-query rights for the verified official executable. Phoinex does not inspect Roblox process memory.

**Not reported:** FPS, frame time, in-game server ping and inferred AFK state. Those values are not available through the current non-invasive telemetry path and are deliberately displayed as unavailable. The Network Helper is a fixed-endpoint HTTPS reachability check, not a game-ping measurement.

### Built-in tools

| Tool | What it does |
|---|---|
| Feature library | Presents the built-in tools as a status catalogue. Each available tool opens a dedicated workspace instead of stacking every utility form on one page. |
| Feature configuration | Uses embedded JSON Schemas to expose supported booleans, bounded numbers, enums and text values as visual controls, with an advanced JSON editor for complex values. Base, Account and Game inheritance is validated on save; feature-only share codes remain supported. |
| Screenshot Vault | Recursively indexes images inside a folder you choose. It has depth, entry, size and pixel limits; does not follow symlinks; loads previews only when requested. |
| Screenshot Effects | Creates a new processed PNG from a selected image using a preset. The source image is not overwritten. |
| Data-only packs | Imports supported theme/profile archives with size, path, file-type and SHA-256 checks, durable transactions, recovery and previous-version backups. Archives are not executable plugins. |
| Read-only FFlag catalogue | Compares two JSON snapshots that you explicitly select. Phoinex does not search for or write Roblox configuration. |
| Audio Bus | Reads and changes the official Roblox Player's Windows audio session. Other applications and the system master volume are untouched. |
| Input handling | Phoinex does not install global keyboard or mouse hooks. |
| Activity Sanitiser | Optional Discord desktop Rich Presence using your own public Application ID and local IPC. No Discord OAuth token or cookie is collected. |
| RAM Parker | Optional, reversible below-normal Windows process priority for the verified Roblox Player. It does not access memory or terminate the process. |
| Network Helper | Tests TCP reachability to three fixed public Roblox HTTPS endpoints on port 443. It does not scan ports or discover game servers. |
| Crash Forensics | Creates a small, opt-in redacted diagnostics ZIP. Review it before sharing. |

See [MOD_CATALOG.md](MOD_CATALOG.md) for the full module-by-module scope and known limitations.

## 🎨 Visual system

Phoinex uses the shared `phenoix-ui` design system: deep black surfaces, warm gold, ember orange, restrained crimson, shared components and a persistent native navigation rail. The application shell is designed for a minimum 1024 × 680 logical-pixel window and adapts content by available width. The Accounts screen links Roblox identities through the official consent page, with clear linked/local-only states and encrypted refresh-token storage. The logo and application icon are bundled locally. Experience names, public player counts and game artwork are fetched from Roblox's public services when the catalogue is opened; those read-only requests do not need an account or cookie.

| Token | Value |
|---|---|
| Canvas | <code>#0A0909</code> |
| Panel | <code>#161210</code> |
| Primary accent | <code>#F6B345</code> |
| Crimson | <code>#C43827</code> |
| Border | <code>#38271D</code> |
| Primary text | <code>#F8F1E5</code> |
| Muted text | <code>#A99584</code> |

## 🛡️ Security & Roblox integrity

Phoinex is designed to stay outside the Roblox client boundary:

- No injection, DLL loading, manual mapping, process-memory read/write, client patching or code modification.
- No Roblox installation file replacement or client asset patching.
- No Roblox password, browser cookie, .ROBLOSECURITY cookie or Roblox Player session credential collection. Optional OAuth linking requests only openid/profile identity scopes; only the refresh token is stored, protected by current-user Windows DPAPI. Public catalogue requests remain unauthenticated and read-only.
- No private-server code or JobId extraction.
- No automated gameplay, click simulation, keypress loops, trades, chat or social actions.
- No second Roblox game client is created by the companion.
- Process telemetry queries the exact official Player image with limited Windows query access; it does not use PROCESS_VM_READ, PROCESS_VM_WRITE or PROCESS_CREATE_THREAD.
- Diagnostics are opt-in and redact account identifiers and local paths.

A linked account confirms the identity returned by Roblox OAuth, but does not prove which account the separate Roblox Player is signed into. Phoinex never reads or imports the Player's cookies.

Read [SECURITY.md](SECURITY.md) and [ARCHITECTURE.md](ARCHITECTURE.md) before contributing to process, launcher or archive code.

## 🧱 Technology

| Layer | Choice |
|---|---|
| Language | Rust 1.100.1 · Edition 2024 |
| Target | x86_64-pc-windows-msvc |
| Desktop UI | egui 0.37 + eframe + OpenGL/glow |
| Windows integration | windows-sys through the isolated phenoix-win32 crate |
| Data | Local JSON and user-selected files |
| Screenshot processing | Rust image crate |
| Update verification foundation | Ed25519 manifest verifier and SHA-256 validation |
| Licence | MIT |

Phoinex does not require Electron, Chromium, WebView2, Tauri, Python or Node at runtime. Existing internal crate identifiers and the legacy data-folder names are retained for compatibility with earlier development builds.

## 🔨 Build from source

Requirements:

- Windows 10 or Windows 11, x64.
- Visual Studio 2022 Build Tools with the C++ workload and Windows SDK.
- Rust 1.100.1 and the MSVC target.

~~~powershell
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
rustup target add --toolchain 1.100.1 x86_64-pc-windows-msvc

cargo fmt --all -- --check
cargo test --workspace --locked
cargo build --release --locked --target x86_64-pc-windows-msvc
~~~

The executable output is:

~~~text
target/x86_64-pc-windows-msvc/release/RobloxPhoinex.exe
~~~

See [BUILDING.md](BUILDING.md) for portable packaging, checksums and signing notes.

## 🗂️ Repository layout

~~~text
crates/
├── phenoix-app/       Native application entry point and page composition
│   ├── navigation.rs  Primary and tools navigation model
│   ├── screens/        Dedicated screen renderers
│   └── ui.rs          App-specific formatting helpers
├── phenoix-ui/        Shared egui presentation primitives
├── phenoix-core/      Domain contracts and state machines
├── phenoix-accounts/  Local profile and configuration stores
├── phenoix-vault/     Protected local secret storage foundation
├── phenoix-mods/      Built-in feature registry and schemas
├── phenoix-launch/    Launch transaction and rollback
├── phenoix-update/    Signed update verification
├── phenoix-ipc/       Local URI routing and broker contracts
├── phenoix-diag/      Redaction and diagnostics export
└── phenoix-win32/     Isolated Win32 integration

assets/
├── brand/             Phoinex vector mark, wordmark and app icons
└── readme/            README hero and interface concept renders

schemas/mods/          Built-in JSON Schema configuration
.github/workflows/     Windows CI, release and push notifications
~~~

## 📌 Known limitations

Phoinex is a native companion, not an attempt to reimplement Roblox. These are intentionally not included:

- FPS / frametime capture or an FPS cap.
- In-game server ping or server-region detection.
- Automated player tracking, friend-join alerts or global player search.
- A mirrored Roblox marketplace or in-app message client.
- Macros, gameplay automation or input injection.
- Automatic updates: the signed-manifest verification foundation exists, but the production public key and rollback updater are not configured.
- Authenticode signing: the community release is unsigned.

Do not interpret an unimplemented catalogue specification as a working feature. Availability is described in the current runtime table and [MOD_CATALOG.md](MOD_CATALOG.md).

## 🧭 Project documentation

- [Desktop design system](DESIGN.md)
- [UI revamp implementation audit and release gates](UI-REVAMP-AUDIT.md)
- [Architecture and implementation contract](ARCHITECTURE.md)
- [Built-in feature catalogue](MOD_CATALOG.md)
- [Security model](SECURITY.md)
- [Windows build and release notes](BUILDING.md)
- [Verification and acceptance tests](TESTING.md)
- [Contributing guide](CONTRIBUTING.md)

## 💬 Support servers

Need a hand, want to report a bug or follow updates? Join either Phoinex community:

<p align="center">
  <a href="https://discord.gg/Qbgcjfk5S7"><strong>Join Phoinex on Discord</strong></a>
  &nbsp; · &nbsp;
  <a href="https://yapin.gg/invite/SNZR"><strong>Join Phoinex on Yapin</strong></a>
</p>

## 🏆 Credits

**Phoinex was made by TruSnooze / Truwty.**

The product direction, application and repository are created and maintained by **TruSnooze (Truwty)**. Thanks to everyone who tests builds, reports issues and helps improve the project.

## Licence and disclaimer

Released under the [MIT License](LICENSE). Third-party dependencies retain their own licences.

Roblox is a trademark of Roblox Corporation. Phoinex is an independent community project and is not affiliated with, endorsed by or sponsored by Roblox Corporation.
