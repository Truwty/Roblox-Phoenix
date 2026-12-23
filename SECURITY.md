# Security model

## Scope

Roblox Phoinex is a local Windows companion and launcher. It is not an executor, cheat, exploit, client patcher, anti-cheat bypass, credential manager for Roblox accounts, or Roblox replacement client.

## Roblox integrity boundary

The official Roblox third-party-program guidance says third-party tools must not change how Roblox runs, displays content, or protects user data. It explicitly lists changing the Roblox application, files or memory and replacing images, sounds, fonts, cursors or themes. Phoinex therefore:

- never opens Roblox with PROCESS_VM_READ, PROCESS_VM_WRITE or PROCESS_CREATE_THREAD;
- never injects, maps, hooks or patches client code;
- never installs global keyboard or mouse hooks;
- never changes Roblox install files, assets, internal FFlags or ClientAppSettings;
- never alters Hyperion/Byfron, security checks, anti-tamper state, debugger state or kernel drivers;
- never scrapes cookies from browsers, Roblox processes or local storage;
- never stores .ROBLOSECURITY, Roblox passwords, browser cookies or Roblox Player session cookies;
- never stores OAuth access tokens or authorization codes on disk; an explicitly authorised OAuth refresh token is stored only encrypted with current-user DPAPI;
- never enumerates private servers or automates private-server joining.

Any contribution that crosses these boundaries is rejected, regardless of whether it appears to work.

## Assets and features

The phrase "mod" means a Phoinex configuration or external companion feature. Texture packs target Phoinex UI assets, the user's desktop or exported screenshot copies. FFlag support is a read-only JSON catalogue. ReShade is replaced with screenshot post-processing. FPS controls are advisory and use official settings; telemetry is external and read-only. Public Phoinex builds do not install global keyboard or mouse hooks.

## Threat model

Protected assets:
- private-server bookmark URLs and their embedded link codes;
- local profile metadata and per-user preferences;
- update signing public key and executable integrity;
- exported logs, file paths, account labels and user-selected media.

Adversaries:
- malicious or malformed .phenoixpack archives;
- compromised or newly published dependencies;
- hostile local named-pipe/URI callers;
- crafted log files and path traversal;
- compromised update mirrors or redirect targets;
- accidental disclosure in logs, crash dumps, ZIP filenames or clipboard.

Out of scope:
- a local administrator or kernel compromise;
- malware already running as the same Windows user;
- a user deliberately installing an untrusted build or replacing the pinned public key;
- protection against someone with physical access to an unlocked Windows session.

## Account and vault rules

Community bookmarks accept only HTTPS Discord invite, Yapin invite and Roblox Communities destinations. URL credentials, custom ports, query strings, fragments, arbitrary hosts and Roblox game/private-server URLs are rejected. Feature configuration share codes contain one feature ID and JSON object only; they exclude account identifiers and are loaded into the editor for schema validation before saving. Account profiles can be linked using Roblox's official OAuth 2.0 authorization-code flow with PKCE and the minimum openid/profile scopes. The user signs in and approves access on Roblox's own page. Only the refresh token is persisted, encrypted with current-user DPAPI; short-lived access tokens and authorization codes remain memory-only. This is identity linking for Phoinex and does not sign in or switch the separate official Roblox Player session.

The vault uses current-user DPAPI with product/version-specific optional entropy. Private-server bookmark URLs are encrypted at rest. Plaintext is wrapped in Zeroizing<Vec<u8>> and Debug always returns a fixed redacted string. Do not use machine-scope DPAPI. A DPAPI failure must not fall back to plaintext.

No secret is allowed in:
- tracing fields, panic messages, crash reports or diagnostic ZIPs;
- exception strings surfaced in UI;
- filenames or ZIP entry names;
- clipboard by default;
- update URLs or query strings written to logs.

## Imported package rules

A .phenoixpack is data-only. Import code must:
1. enforce archive, entry-count and uncompressed-size bounds;
2. reject absolute paths, drive prefixes, '..', ADS colons, symlinks and reparse-point escapes;
3. reject duplicate case-folded paths on Windows;
4. canonicalise each destination under the Phoinex data root;
5. allow only a fixed set of schema-approved data extensions;
6. verify publisher signature where present and require explicit local trust for unsigned packs;
7. parse JSON with deny_unknown_fields / additionalProperties=false;
8. install via a durable transaction journal and byte-identical rollback.

A valid Ed25519 signature proves the package came from the signer and was not altered. It does not prove that the data is safe.

## IPC and URI security

The named pipe and single-instance mutex use protected explicit DACLs granting access only to their owner and SYSTEM. Remote pipe clients are rejected. The UI child must be the broker's direct OS child and must present a one-time nonce issued in its private process environment before the UI is started. Protocol messages are length-prefixed, versioned, <=16 KiB and schema-validated. Local pipe connections and partial-request reads are limited to five seconds. URI routing registers only the Phoinex-owned phenoix:// scheme; Roblox's roblox-player: association is never replaced. Do not log complete URI query strings.

## Update security

The client verifies a detached Ed25519 signature over exact raw manifest bytes before parsing. It checks URL host/HTTPS, redirects, size limit, exact length, SHA-256, OS build and SemVer downgrade policy. The public key is compiled into the official release. The private key is kept outside the repository in release automation. Authenticode signing is additional Windows publisher identity, not a replacement for manifest signing.

## Diagnostics

Diagnostics are opt-in and redacted before writing output. HWIDs are not collected. Roblox logs are included only after explicit selection. The ZIP exporter uses generic filenames and scans decompressed entry content and names for synthetic secrets in tests. Do not generate process memory dumps.

## Security reporting

Report vulnerabilities privately to the repository owner rather than publishing a working exploit or bypass. Do not include Roblox credentials, private server codes or real user logs in an issue. Maintainers should rotate compromised update keys and publish a signed revocation/replacement release if a signing key is exposed.


### Discord Rich Presence

The optional Activity Sanitiser communicates only with the local Discord desktop IPC named pipe. It uses the user's own public Discord Application ID for basic SET_ACTIVITY, requests no OAuth token or Discord credentials, and sends only user-approved activity text and fields. URL-like and private-server-like text is rejected. No Roblox server/private-server link or query parameter is collected or transmitted.


## Process monitoring and window focus

The Process Monitor accepts only the official RobloxPlayerBeta.exe in the current user's canonical Roblox Versions directory. For telemetry it requests PROCESS_QUERY_LIMITED_INFORMATION and uses Windows process-time and process-memory-counter APIs. It never requests PROCESS_VM_READ, PROCESS_VM_WRITE, PROCESS_CREATE_THREAD, suspend/resume or terminate access. Window focus enumerates visible top-level windows and asks Windows to foreground the verified process window; it does not send keyboard or mouse events. Audio mute/restore is scoped to the Roblox Core Audio session.
