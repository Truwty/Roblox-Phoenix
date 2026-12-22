# Contributing to Roblox Phenoix

Thanks for taking an interest in Roblox Phenoix. The project is a native Rust Windows companion launcher. Contributions should improve usability, reliability, performance or security without modifying the Roblox client.

## Development environment

- Windows 10 or Windows 11, x64
- Visual Studio 2022 Build Tools with the C++ workload and Windows SDK
- Rust 1.100.1
- Target: `x86_64-pc-windows-msvc`

Install the pinned toolchain and target:

```powershell
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
rustup target add --toolchain 1.100.1 x86_64-pc-windows-msvc
```

## Before opening a pull request

Run:

```powershell
cargo fmt --all
cargo test --workspace --locked
cargo build --release --locked --target x86_64-pc-windows-msvc
```

CI repeats formatting, the complete workspace test suite and the Windows x64 release build.

## Architecture rules

- Keep unsafe Rust inside `phenoix-win32`. Every unsafe block must have a precise safety comment.
- Keep domain contracts and state transitions in `phenoix-core`.
- Keep user-owned persistent data under the Phenoix data directory.
- Use atomic file replacement and backup/recovery paths for persistent updates.
- Validate all external input, archive paths, sizes, versions and hashes before writing.
- Never execute code from imported packs. Packs are data only.
- Never store Roblox passwords, browser cookies, `.ROBLOSECURITY`, session tokens or private-server access codes.
- Never inject into Roblox, write to Roblox memory or client files, bypass Hyperion/Byfron, or use undocumented client endpoints.
- Do not label a feature as implemented until it has working runtime code and tests.

## Testing expectations

Add tests for:
- valid and invalid state transitions;
- malformed JSON, oversized inputs and path traversal;
- archive hashes, duplicate paths and rollback;
- secret/path redaction;
- account and feature-profile persistence;
- Windows API failure paths where the wrapper can be isolated.

For any new Windows API integration, document the capability, permissions, teardown behaviour and failure mode. Prefer explicit opt-in and fail-closed behaviour for input, process and diagnostic features.

## Pull request checklist

- [ ] The change respects the security boundaries above.
- [ ] Formatting and all workspace tests pass.
- [ ] New external inputs have bounds and validation.
- [ ] Persistent writes are recoverable.
- [ ] Documentation reflects what is implemented today.
- [ ] No secrets, webhook URLs, local user paths or credentials are committed.
