# Windows build, signing and release

## Toolchain

The project pins Rust 1.100.1 and Edition 2024. On Windows 10/11 x64, install the Visual Studio 2022 Build Tools C++ workload (MSVC linker and Windows SDK), then run:

    rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
    rustup target add --toolchain 1.100.1 x86_64-pc-windows-msvc
    rustup show active-toolchain

The target is x86_64-pc-windows-msvc. .cargo/config.toml requests static CRT linking with -C target-feature=+crt-static. This removes a separate VC++ redistributable requirement; Windows system DLLs remain OS dependencies.

## Build

After Cargo.lock has been committed:

    cargo build --release --locked --target x86_64-pc-windows-msvc
    cargo test --workspace --locked
    cargo clippy --workspace --all-targets --locked -- -D warnings

## Portable ZIP

The Windows CI portable archive includes `portable.flag` beside `RobloxPhenoix.exe`. When that marker is present, the app stores its Phenoix data under `phenoix_data/` beside the executable instead of using `%LOCALAPPDATA%\\RobloxPhenoix`. Extract the complete ZIP to a user-writable folder before running it; do not launch the executable from inside the ZIP viewer.

The output path is:

    target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe

The initial repository bootstrap workflow generates Cargo.lock once on a Windows runner, validates the locked graph and commits the resulting lockfile to the pushed branch. All later builds require the committed lockfile. Do not remove --locked in release automation.

For reproducible release notes, record rustc -Vv, cargo -V, Windows SDK version, target triple, Git commit, dependency lockfile hash and build workflow run URL.

## Authenticode signing

Obtain signtool.exe from the Windows SDK. The release signing certificate and private key must stay in a secure release environment or hardware-backed signing service; never commit a PFX or password.

Example SHA-256 Authenticode signing with RFC 3161 timestamp:

    signtool.exe sign /fd SHA256 /td SHA256 /tr https://timestamp.digicert.com /a .\target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe

Verify:

    signtool.exe verify /pa /all /v .\target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe

Unsigned community builds remain possible. Only official maintainer builds may use the official publisher certificate and official update signing key. A locally compiled build cannot claim the official signature.

## SHA-256 sidecar

    Get-FileHash -Algorithm SHA256 .\target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe | ForEach-Object { $_.Hash.ToLowerInvariant() + '  RobloxPhenoix.exe' } | Set-Content -Encoding ascii .\target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe.sha256

Equivalent CLI:

    certutil -hashfile .\target\x86_64-pc-windows-msvc\release\RobloxPhenoix.exe SHA256

The detached update manifest signature is generated separately by the release pipeline using the protected Ed25519 private key. Never publish a private key in this repository.

Current status: signed-manifest verification and policy validation are implemented, but the repository has no production key pair, pinned public key or PHENOIX_UPDATE_SIGNING_KEY release secret. Do not enable automatic updates until the maintainer generates a dedicated Ed25519 key pair, verifies and pins the public key in the client, and stores the private key in a protected external secret store. Never paste the private key into source control or chat.

## Single-executable audit

Before release:
- inspect PE imports and confirm non-system runtime DLLs are not required;
- confirm no WebView2Loader, Chromium, Node, Python, helper EXE, plugin DLL or driver is shipped;
- scan the output for unexpected embedded secrets and debug paths;
- preserve PDB files as restricted build artefacts for symbolication;
- publish third-party notices for all linked crates;
- verify Authenticode and detached manifest signatures on a clean Windows 10/11 VM.
