<p align="center">
  <img src="assets/brand/phoenix-mark.svg" width="150" alt="Roblox Phenoix phoenix mark" />
</p>

<p align="center">
  <img src="assets/readme/hero.svg" width="100%" alt="Roblox Phenoix — a sharper companion for your Roblox setup" />
</p>

<p align="center">
  <a href="https://github.com/Truwty/Roblox-Phoenix/actions/workflows/windows-ci.yml"><img src="https://github.com/Truwty/Roblox-Phoenix/actions/workflows/windows-ci.yml/badge.svg?branch=main" alt="Windows CI" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-C47C3D?style=flat-square" alt="MIT licence" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11-34332F?style=flat-square" alt="Windows 10 and 11" />
  <img src="https://img.shields.io/badge/language-Rust%202024-34332F?style=flat-square" alt="Rust 2024" />
  <img src="https://img.shields.io/badge/runtime-native%20x64-C47C3D?style=flat-square" alt="Native x64" />
</p>

<p align="center">
  <strong>A security-first Roblox companion launcher for Windows.</strong><br />
  Profiles, external tools, user-owned media and diagnostics — in one focused desktop app.
</p>

<p align="center">
  <a href="#-features">Features</a> ·
  <a href="#-screens">Screens</a> ·
  <a href="#-security-first-by-design">Security</a> ·
  <a href="#-build-from-source">Build</a> ·
  <a href="#-roadmap">Roadmap</a> ·
  <a href="#-contributing">Contributing</a>
</p>

---

## The idea

**Roblox Phenoix** is a native Windows companion built in Rust. It brings local account profiles, carefully scoped Windows utilities, user-owned screenshot tools, diagnostics and configuration packs into one place — without modifying the Roblox client.

The goal is simple: a sharp, low-overhead desktop tool that respects the game, the operating system and the user's data.

> **Phenoix is not an executor, cheat, client patcher or Hyperion bypass.** It does not inject into Roblox, write to game memory, replace client assets or collect Roblox session cookies.

## 🖥️ Screens

The visuals below are **design preview renders**, not screenshots of the live executable. No captured Windows desktop screenshots have been checked in yet; these renders will remain labelled previews until a real Windows session has been captured.

<p align="center">
  <img src="assets/readme/dashboard-preview.svg" width="100%" alt="Phenoix dashboard interface direction preview" />
</p>

<p align="center">
  <img src="assets/readme/features-preview.svg" width="100%" alt="Phenoix feature catalog preview render" />
</p>

## ⚙️ Features

Phenoix has 12 built-in feature modules. The table deliberately distinguishes a written specification from working runtime code — a module is not marked complete just because its schema or design exists.

| Feature | What currently works | Status |
|---|---|---|
| Frame Pacer | Local JSON settings can be saved; no FPS cap or ETW telemetry is active. | Settings only |
| Phenoix Asset Packs | Imports hash-checked, data-only archives with a durable install journal; interrupted swaps roll back on next start and previous versions are retained as backups. Packs are unsigned. | Transactional importer |
| FFlag Catalogue | Compares two user-selected scalar JSON snapshots; never writes Roblox settings. | Basic viewer |
| Audio Bus | Reads/adjusts the official Roblox Player Core Audio session. Other apps and master volume remain untouched. | Windows x64 CI passed; live mixer test pending |
| Screenshot Effects | Five non-destructive presets write new PNG files. | Basic processor |
| Input Guard | Opt-in low-level hook suppresses only LWIN/RWIN while the official Roblox Player is foreground; other events are not stored. | Windows CI passed; live focus test pending |
| Activity Sanitiser | Local Discord Rich Presence via Discord IPC; public Application ID, no OAuth token, no server-link support. | Windows x64 CI passed; live Discord test pending |
| Screenshot Vault | Recursively indexes up to 500 selected-folder images; **Preview** loads a downscaled image on demand and **Use for effects** opens the Effects tool with that file selected. | Windows x64 preview tests passed; live folder acceptance pending |
| Network Helper | TCP reachability checks for three fixed Roblox HTTPS endpoints on port 443. | Basic checker |
| Crash Forensics | Creates a small, opt-in redacted diagnostics ZIP. | Basic exporter |
| RAM Parker | Explicitly lowers the exact Roblox Player process to below-normal priority; restores the original value on normal close and leaves later manual changes untouched. | Basic priority control |
| Modpack Profiles | Imports JSON-only data packs with size, path and SHA-256 checks; unsigned and never executed. | Basic importer |

The table describes the current runtime, not the long-term design. See [MOD_CATALOG.md](MOD_CATALOG.md) for capability boundaries and remaining work.


## ✅ What works in the current executable

The current app has usable local-first tools:

- **Desktop branding:** the copper phoenix mark is embedded as the native window/taskbar icon; it is loaded locally and needs no external asset fetch.
- **Account profiles:** create, select and delete local labels with username, display name and public numeric user ID. No Roblox credentials are stored and account switching stays in the official Roblox app.
- **Saved experiences:** save a name and public place ID, then open it through Roblox's registered direct-to-app URI, falling back to the public experience page. Roblox marks its public deep-link flow as deprecated, so this handoff is best-effort. Private-server access codes are not accepted.
- **Layered feature configuration:** save JSON objects at Base, Account or Game scope. Resolution follows Base → Account → Game, with later object keys overriding earlier ones. Saved configuration is validated against the embedded feature schema and safety invariants before it is written. Account/Game layers may be partial, but the merged Base → Account → Game result must be valid.
- **Official launching:** open the official Roblox desktop handler, Roblox website or a numeric public Place ID.
- **FFlag snapshot comparison:** compare two user-selected JSON objects and see added, removed and changed scalar keys. It never writes Roblox client settings.
- **Screenshot Vault:** recursively index up to 500 image files in the selected folder (depth 5), excluding symlinks and paths outside the root. **Preview** loads a downscaled image on demand (maximum 720 × 480); the source must be at most 32 MiB and 4096 × 4096 pixels. **Use for effects** carries the selected image into the Effects tool. Previews never modify the source; there is no continuous watcher or thumbnail grid.
- **Screenshot Effects:** grayscale, sepia, warm, cool and high-contrast processing. A new PNG is created in Phenoix data; the source image is untouched.
- **Data-only packs:** import .phenoixpack theme/profile archives after size, path, file-type and SHA-256 checks. Installs use a durable journal, recover interrupted swaps on next start, and retain the previous version as a backup. Browse retained backups after restarting Phenoix and restore a previous pack from the Modules page; the version it replaces becomes the next backup. Packs are unsigned and never executed.
- **Network Helper:** check TCP reachability for three fixed Roblox HTTPS hosts on port 443. This is not a game-ping measurement.
- **Crash Forensics:** create a small, opt-in redacted diagnostics ZIP without memory dumps.
- **Audio Bus:** read and adjust the official Roblox Player's active Windows audio session. Other applications and the system master volume are left untouched; Windows still owns the session.
- **Input Guard:** optionally block only the left/right Windows keys while the official Roblox Player is foreground. The hook is removed when disabled or the UI closes; no other key events are logged or stored.
- **Activity Sanitiser:** uses your own public Discord Application ID with Discord desktop's local Rich Presence IPC. It sends only the activity label and explicitly selected place ID/account username, requests no OAuth token, and rejects URL/private-server-like text. Server/private-server links are never collected or transmitted.
- **RAM Parker:** optionally lower the official Roblox Player process to below-normal priority for the current session. The previous value is restored on normal Phenoix close; forced termination may require a manual reset in Task Manager.

The app does not read Roblox passwords, cookies, tokens or private-server codes.
## 🛡️ Security-first by design

The boundary is strict:

- **No Hyperion / Byfron tampering.** No DLL injection, manual mapping, API hooking, process memory access, debugger spoofing or kernel drivers. RAM Parker changes only the documented Windows process priority class after an explicit click.
- **No Roblox client file replacement.** Texture packs and themes target Phenoix, the user's desktop or exported screenshot copies — never Roblox installation or game assets.
- **No hidden authentication handling.** Phenoix does not read, import or store `.ROBLOSECURITY`, browser cookies, Roblox passwords or session tokens. Roblox sign-in remains in the official client/browser flow.
- **No private server discovery or code handling.** Phenoix does not enumerate servers, extract live JobIds or collect private-server access codes.
- **No executable modpacks.** Imported `.phenoixpack` files are unsigned data-only archives with size, type, path and SHA-256 checks. Hash checks do not authenticate a publisher.
- **Diagnostics are opt-in.** Exports redact secrets and local identifiers before packaging.

Read the complete [security model](SECURITY.md) before contributing to launch, process or archive-handling code.

## 🧱 Technology

| Layer | Choice |
|---|---|
| Language | Rust 1.100.1 · Edition 2024 |
| Target | `x86_64-pc-windows-msvc` |
| UI | egui 0.37 + OpenGL/glow |
| Platform layer | Win32 through the isolated `phenoix-win32` crate |
| Vault | Windows DPAPI + zeroising secret buffers |
| Update integrity | Ed25519 signature + SHA-256 verification |
| Distribution target | One standalone `RobloxPhenoix.exe` |
| Licence | MIT |

There is no Electron, Chromium, WebView2, Tauri, Python or Node runtime requirement. The UI is event-driven rather than a permanent idle 60 FPS loop. The target working-set budgets are **under 60 MiB with the UI open** and **under 20 MiB for the parked broker**; these remain acceptance targets until the Windows soak test has been implemented and run.

## 🚀 Build from source

### Requirements

- Windows 10 or Windows 11, x64
- Visual Studio 2022 Build Tools with the C++ workload and Windows SDK
- Rust 1.100.1 with the MSVC target

### Compile

Open PowerShell in the repository:

```powershell
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
rustup target add --toolchain 1.100.1 x86_64-pc-windows-msvc

cargo build --release --locked --target x86_64-pc-windows-msvc
```

The intended executable output is:

```text
target/x86_64-pc-windows-msvc/release/RobloxPhenoix.exe
```

The project is still in active development. The single-instance broker, tray and bounded local IPC are implemented in source; Windows CI and live broker/UI lifecycle checks remain outstanding. Signed-manifest policy and bounded HTTPS staging downloads are implemented, but the official update key and executable rollback activation are not configured, so automatic updates remain disabled. Windows CI builds an unsigned development executable. See [BUILDING.md](BUILDING.md) for signing, hashes and release requirements.

## 🗂️ Repository map

```text
crates/
├── phenoix-app/       Application entry point
├── phenoix-ui/        egui shell and visual system
├── phenoix-core/      Domain contracts and state machines
├── phenoix-accounts/  Local profile metadata
├── phenoix-vault/     Zeroising secret storage
├── phenoix-mods/      Static feature registry and schemas
├── phenoix-launch/    Launch transaction and rollback
├── phenoix-update/    Signed update verification
├── phenoix-ipc/       URI routing and IPC contracts
├── phenoix-diag/      Redaction and diagnostic export
└── phenoix-win32/     The only crate allowed to use unsafe Win32 FFI

assets/
├── brand/             Phoenix logo artwork
└── readme/            README preview renders

schemas/mods/          12 JSON Schema 2020-12 feature configs
.github/workflows/     Windows CI and push notification automation
```

## 📦 Portable build

The Windows x64 Actions artifact includes a portable ZIP. Extract the full archive to a user-writable folder and run `RobloxPhenoix.exe`; the included `portable.flag` makes data live in the adjacent `phenoix_data/` folder. The package is unsigned and includes a SHA-256 sidecar for the executable.

## 🧭 Roadmap

- [x] Establish the Rust workspace and crate boundaries
- [x] Create the 12 closed JSON configuration schemas
- [x] Define account, feature and launch/update state contracts
- [x] Add the initial egui shell and visual design system
- [x] Persist local account profile metadata and active selection
- [x] Launch the official Roblox client and numeric public place IDs through registered URI handlers
- [x] Add fixed-endpoint Roblox connectivity checks
- [x] Add an opt-in redacted diagnostics ZIP export
- [x] Add user-selected screenshot gallery indexing
- [x] Add on-demand, path-confined screenshot previews with source-preserving downscaling
- [x] Add non-destructive screenshot effect presets
- [x] Add user-imported read-only FFlag snapshot comparison
- [x] Add fixed-endpoint network diagnostics
- [x] Add data-only theme and profile archive import
- [x] Add Base → Account → Game local configuration inheritance
- [ ] Verify Core Audio session control in the Windows x64 build and live mixer isolation test
- [x] Add the DPAPI adapter foundation and security model
- [x] Publish the 12-module implementation catalogue
- [ ] Verify the broker/tray, protected mutex/pipe ACL, UI-worker nonce handshake and live broker lifecycle on Windows
- [x] Complete the durable transaction journal and startup recovery
- [ ] Implement remaining external runtimes (ETW telemetry); Input Guard and Activity Sanitiser pass Windows CI, with live focus/Discord checks outstanding
- [ ] Pin the official update public key and implement/test the same-image rollback swapper; HTTPS staging download is implemented
- [ ] Pass the 50-cycle Windows memory soak
- [ ] Pass clean Windows 10 and Windows 11 release verification
- [ ] Produce and sign the standalone release executable

Roadmap checkboxes are updated only when the corresponding work is implemented and verified.

## 🤝 Contributing

Contributions are welcome — especially Windows testing, Rust review, accessibility, documentation and security hardening.

1. Read [CONTRIBUTING.md](CONTRIBUTING.md).
2. Keep unsafe code inside `phenoix-win32`.
3. Do not introduce Roblox client modification, injection, exploit or anti-cheat evasion functionality.
4. Add tests for state transitions, rollback, redaction and malformed input.
5. Run formatting and the workspace tests before opening a pull request.

Please report security vulnerabilities privately rather than posting credentials, private-server links or exploit details in public issues.

## 📚 Project documentation

- [Architecture and Rust contracts](ARCHITECTURE.md)
- [12-feature deep dive](MOD_CATALOG.md)
- [Threat model and security rules](SECURITY.md)
- [Windows build and Authenticode signing](BUILDING.md)
- [Verification suite](TESTING.md)
- [Contributing guide](CONTRIBUTING.md)

## Licence and disclaimer

Roblox Phenoix is released under the [MIT License](LICENSE). Third-party dependencies retain their own licences; official release packaging must include the relevant notices.

Roblox is a trademark of Roblox Corporation. This is an independent community project and is not affiliated with, endorsed by or sponsored by Roblox Corporation.
