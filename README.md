# Roblox Phenoix

**Roblox Phenoix** is an open-source, Windows x64 companion launcher and desktop utility for Roblox. The intended release artifact is a standalone executable named `RobloxPhenoix.exe`.

> **Compatibility and safety boundary:** Phenoix does not modify, replace, inject into, hook, or write memory to the Roblox client. It does not bypass Hyperion/Byfron, collect Roblox authentication cookies, or automate private-server discovery. Roblox's official third-party-program guidance prohibits changing the Roblox app, its files, memory, or assets. Phenoix therefore limits itself to documented settings, external Windows facilities, user-owned media, read-only telemetry, and separate companion features.

## Status

This repository has been initialised with the architecture specification and implementation scaffold. It is **not yet a finished launcher or a released executable**. Windows CI is the source of truth for compilation; no local Windows/MSVC build is claimed.

## Design

- Rust 1.100.1, Edition 2024, target `x86_64-pc-windows-msvc`.
- `egui` + OpenGL/`glow` native UI; no Electron, Chromium, WebView2, Tauri, Python, or Node runtime.
- Unsafe Win32 FFI is confined to `phenoix-win32`.
- Account profiles are metadata-only. Roblox sign-in remains in the official Roblox client/browser flow; Phenoix does not read or store `.ROBLOSECURITY` cookies or other Roblox session tokens.
- Private-server bookmark secrets, where enabled, are protected with current-user DPAPI.
- Modpacks contain Phenoix configuration and user-owned companion assets only.
- Self-updates verify a detached Ed25519 signature and SHA-256 before a same-volume swap with boot-health rollback.

## Documentation

- [Architecture and contracts](ARCHITECTURE.md)
- [12-feature catalogue and safety tiers](MOD_CATALOG.md)
- [Security model](SECURITY.md)
- [Windows build and signing](BUILDING.md)
- [Verification suite](TESTING.md)

## Build

On Windows with the Rust 1.100.1 MSVC toolchain installed:

```powershell
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
rustup target add --toolchain 1.100.1 x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

The first Windows CI bootstrap generates and commits the dependency lockfile before enforcing locked builds. See [BUILDING.md](BUILDING.md).

## Open source

The planned source licence is dual MIT/Apache-2.0. Dependencies retain their own licences; release packaging must include the third-party notices. Roblox is a trademark of Roblox Corporation. This project is independent and is not endorsed by Roblox.
