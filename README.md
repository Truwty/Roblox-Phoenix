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

The images below are **design preview renders** showing the interface direction and information hierarchy. They are not captures of the live executable. The desktop app now has working navigation and core launch/profile screens; the previews will be replaced with real captures as the UI stabilises.

<p align="center">
  <img src="assets/readme/dashboard-preview.svg" width="100%" alt="Phenoix dashboard interface direction preview" />
</p>

<p align="center">
  <img src="assets/readme/features-preview.svg" width="100%" alt="Phenoix feature catalog preview render" />
</p>

## ⚙️ Features

Phenoix has 12 built-in feature modules. The table deliberately distinguishes a written specification from working runtime code — a module is not marked complete just because its schema or design exists.

| Feature | Purpose | Current implementation status |
|---|---|---|
| Frame Pacer | Target presets and read-only frame-time telemetry | Specification |
| Phenoix Asset Packs | Themes for Phenoix and user-owned media | Specification |
| FFlag Catalogue | Import and compare snapshots without writing to Roblox | Specification |
| Audio Bus | Per-application Windows Core Audio controls | Specification |
| Screenshot Effects | Non-destructive effects on exported screenshots | Specification |
| Input Guard | Opt-in Windows-key suppression while the game is foreground | Specification |
| Activity Sanitiser | Privacy-filtered Discord Rich Presence | Specification |
| Screenshot Vault | Open and organise a user-selected screenshot folder | Basic folder support |
| Network Helper | TCP checks against three fixed Roblox HTTPS endpoints | Implemented |
| Crash Forensics | Opt-in, redacted diagnostics ZIP export | Implemented (basic) |
| RAM Parker | Conservative external Windows process controls | Specification |
| Modpack Profiles | Signed, data-only packs and dependency resolution | Specification |

See [MOD_CATALOG.md](MOD_CATALOG.md) for each module's tier, configuration schema, execution boundaries, failure handling and expected resource impact. The other nine modules remain specifications and are not exposed as working toggles.


## ✅ What works in the current executable

The first usable core is in place:

- **Local account profiles:** add, select and remove profiles; metadata is stored in a versioned JSON file under the current user's local application data. These are labels, not Roblox login sessions.
- **Official Roblox launch:** open the installed Roblox client through its registered Windows URI handler, or send a numeric public place ID through Roblox's official deep link.
- **Network Helper:** test TCP connectivity to `www.roblox.com`, `apis.roblox.com` and `setup.rbxcdn.com` on port 443. It does not scan ports or discover hosts.
- **Crash Forensics:** create an opt-in ZIP with application and platform metadata. The current export is intentionally small and does not collect memory dumps.
- **Screenshot folder access:** create and open a user-selected folder. Continuous watching, indexing and screenshot effects are not implemented yet.

The selected local account profile does **not** switch Roblox credentials. Sign in or switch accounts inside the official Roblox app. The module list displays remaining work as planned rather than pretending it is active.

## 🛡️ Security-first by design

The boundary is strict:

- **No Hyperion / Byfron tampering.** No DLL injection, manual mapping, API hooking, process memory writes, debugger spoofing or kernel drivers.
- **No Roblox client file replacement.** Texture packs and themes target Phenoix, the user's desktop or exported screenshot copies — never Roblox installation or game assets.
- **No hidden authentication handling.** Phenoix does not read, import or store `.ROBLOSECURITY`, browser cookies, Roblox passwords or session tokens. Roblox sign-in remains in the official client/browser flow.
- **No private server discovery.** User-supplied bookmark links may be stored using current-user DPAPI; Phenoix does not enumerate servers or extract live JobIds.
- **No executable modpacks.** Imported `.phenoixpack` files are data-only, signature-checked and path-validated.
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

The project is still in active development. The core launcher now builds and has working profile and launch actions, but most feature modules, the broker/tray, updater and release verification are not complete. A successful source build is not the same thing as a signed public release. See [BUILDING.md](BUILDING.md) for signing, hashes and release requirements.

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

## 🧭 Roadmap

- [x] Establish the Rust workspace and crate boundaries
- [x] Create the 12 closed JSON configuration schemas
- [x] Define account, feature and launch/update state contracts
- [x] Add the initial egui shell and visual design system
- [x] Persist local account profile metadata and active selection
- [x] Launch the official Roblox client and numeric public place IDs through registered URI handlers
- [x] Add fixed-endpoint Roblox connectivity checks
- [x] Add an opt-in redacted diagnostics ZIP export
- [x] Add user-selected screenshot-folder creation and access
- [x] Add the DPAPI adapter foundation and security model
- [x] Publish the 12-module implementation catalogue
- [ ] Complete Windows broker, tray icon, single-instance mutex and SID-scoped IPC
- [ ] Complete the durable transaction journal and startup recovery
- [ ] Implement the 12 external / launcher-managed feature runtimes
- [ ] Complete the signed single-EXE updater and rollback swapper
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
