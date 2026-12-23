# Phoinex desktop design system

## Direction

Phoinex uses the Lunar-style information architecture as a reference, not its visual identity. The product remains distinctly Phoinex: black surfaces, warm gold, ember orange and restrained crimson.

## Colour tokens

| Token | Hex | Use |
|---|---|---|
| Canvas | `#0A0909` | Main application background |
| Surface | `#161210` | Cards and panels |
| Raised surface | `#1D1815` | Hoverable cards and controls |
| Border | `#38271D` | Quiet dividers and outlines |
| Gold | `#F6B345` | Primary actions, selected states and section labels |
| Orange | `#ED6F26` | Warm secondary emphasis |
| Crimson | `#C43827` | Errors and rare warning states |
| Text | `#F8F1E5` | Primary content |
| Muted | `#A99584` | Supporting content |

## Shell

- Pinned, collapsible navigation rail; the user controls its width with a visible toggle. Hovering never changes the layout.
- Breadcrumb/search/action header at the top of the content area.
- Main content remains scrollable and uses the full available width.
- Navigation remains available from every page.
- Search is local-only: saved profiles, saved public experiences and built-in Phoinex pages.

## Launchpad

- Personal welcome and a high-contrast brand hero with official Roblox launch, Accounts and Games navigation actions.
- Local profile, saved-game and module counts.
- Saved public experience cards with launch and detail actions.
- Right-hand contextual panels for the selected local profile, verified Roblox Player process detection, and a featured shortcut from the user's own library.
- No fabricated friend presence, recommendations, game analytics, player counts or server status.

## Game library and details

- Cards are generated from local saved experience records only.
- Details show the user-supplied name and numeric public place ID, local selection state and whether a successful launch has been recorded.
- Game-page links open the official Roblox website.
- All launch actions continue through the existing official Roblox launch broker.

## Compatibility and integrity

This is a presentation-layer redesign. Existing JSON stores, launch-profile ordering, account metadata, process-monitor permissions, IPC and Windows integration remain the source of truth. No Roblox client injection, memory reads/writes, client patching, game automation, global catalogue scraping or private-server code storage is introduced.

## Roblox account linking

- The Accounts page is OAuth-first: clear link action, connected identity cards, active-profile state, refresh and unlink controls.
- Use Roblox's official OAuth 2.0 authorization-code flow with PKCE as a public native client; request only the `openid profile` scopes.
- Redirect to the exact registered loopback URL `http://localhost:53682/oauth/callback`. Validate the random state value and exchange the one-time code with the PKCE verifier.
- Only the rotating refresh token is persisted, encrypted with current-user Windows DPAPI. Access tokens and authorization codes remain memory-only.
- A linked Phoinex identity does not switch the distinct session used by the official Roblox Player.
- The manual profile form is retained as a collapsed local-only option and is never labelled as authenticated.

## Accounts visual treatment

- Warm black/charcoal surfaces, restrained copper borders, gold primary action, ember orange highlight and crimson only for errors.
- Connected and local-only profiles have distinct status labels and a single active profile indicator.
- OAuth app setup is visible but secondary; the Client ID is stored locally and never treated as a secret. The UI never requests the OAuth app secret.
