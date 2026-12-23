# Windows build and release

## Toolchain

The workspace pins Rust 1.100.1 and Edition 2024. Build on Windows 10/11 x64 with Visual Studio 2022 Build Tools (C++ workload and Windows SDK).

~~~powershell
rustup toolchain install 1.100.1 --profile minimal --component rustfmt,clippy
rustup target add --toolchain 1.100.1 x86_64-pc-windows-msvc
rustup show active-toolchain
~~~

The target is x86_64-pc-windows-msvc. .cargo/config.toml requests static CRT linking. Windows system DLLs remain OS dependencies.

## Build and test

~~~powershell
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --release --locked --target x86_64-pc-windows-msvc
~~~

The release executable is:

~~~text
target\x86_64-pc-windows-msvc\release\RobloxPhoinex.exe
~~~

## Portable ZIP

The 1.2.0 release package contains the executable and all linked user documentation:

- RobloxPhoinex.exe
- portable.flag
- README.md and the MIT licence
- Security, build, design, architecture, feature-catalogue, testing, contribution and UI-revamp audit guides:
  - SECURITY.md
  - BUILDING.md
  - DESIGN.md
  - ARCHITECTURE.md
  - MOD_CATALOG.md
  - TESTING.md
  - CONTRIBUTING.md
  - CHANGELOG.md
  - UI-REVAMP-AUDIT.md
- The complete bundled `assets/` tree, including brand and README interface previews
- SHA256SUMS.txt, containing the SHA-256 of RobloxPhoinex.exe

Extract the complete archive to a user-writable folder before running the executable. With portable.flag beside the application, Phoinex stores portable data in .\phenoix_data\. Existing internal storage names are retained for compatibility; the default development data folder remains %LOCALAPPDATA%\RobloxPhenoix\. The folder is not renamed or migrated automatically.

## Release automation

Pushing a version tag in the form `v1.2.0` (or a later version matching `Cargo.toml`) triggers the Windows release workflow. It checks formatting, runs all workspace tests and Clippy, builds the Windows x64 executable, packages every user guide and asset, calculates SHA-256 and attaches the executable, checksum and ZIP to a GitHub Release.

Community releases are **unsigned** unless the maintainer separately configures Authenticode signing. Never describe an unsigned executable as signed.

## Authenticode signing

A signing certificate and private key must stay in a secure release environment or hardware-backed signing service. Never commit a PFX, password or signing private key.

Example SHA-256 Authenticode signing:

~~~powershell
signtool.exe sign /fd SHA256 /td SHA256 /tr https://timestamp.digicert.com /a .\target\x86_64-pc-windows-msvc\release\RobloxPhoinex.exe
signtool.exe verify /pa /all /v .\target\x86_64-pc-windows-msvc\release\RobloxPhoinex.exe
~~~

Unsigned community builds remain possible. Only official maintainer builds may use an authorised publisher certificate.

## SHA-256 sidecar

~~~powershell
Get-FileHash -Algorithm SHA256 .\target\x86_64-pc-windows-msvc\release\RobloxPhoinex.exe |
  ForEach-Object { $_.Hash.ToLowerInvariant() + '  RobloxPhoinex.exe' } |
  Set-Content -Encoding ascii .\target\x86_64-pc-windows-msvc\release\SHA256SUMS.txt
~~~

The release workflow generates this file automatically for the published executable.

## Automatic updates

Signed-manifest verification, policy validation and bounded HTTPS staging-download support exist in the source. Automatic updates remain disabled: the production public key is not pinned and the same-image rollback swapper has not passed release verification. Do not enable automatic updates or publish a signed update manifest until those requirements are implemented, tested and configured with protected signing material.

## Release verification

Before distributing a build:

- confirm Windows x64 formatting, workspace tests and release build all pass;
- inspect the published SHA-256 sidecar against the executable;
- verify the ZIP contains the executable, portable flag, documentation and assets;
- inspect PE imports for unexpected non-system runtimes;
- confirm no WebView2, Chromium, Node, Python, helper executable, plugin DLL or driver is bundled;
- scan the artifact for unexpected secrets and debug paths;
- test on clean Windows 10 and Windows 11 systems;
- verify Roblox remains unmodified during all tests.

For architecture, security and manual acceptance details see ARCHITECTURE.md, SECURITY.md and TESTING.md.
