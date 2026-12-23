# Phoinex desktop design system

## Product direction

Phoinex is a native Windows companion for Roblox. The interface should feel like a focused desktop product rather than a collection of unrelated utility forms. It uses Lunar-inspired information architecture as a reference, not its visual identity.

The visual language remains distinctly Phoinex: deep black/obsidian surfaces, warm gold, ember orange and restrained crimson. Gold identifies primary actions and selection; orange is secondary emphasis; crimson is reserved for errors and destructive actions.

## Colour tokens

| Token | Hex | Use |
|---|---|---|
| Canvas | `#090A0D` | Main application background |
| Surface | `#111318` | Cards and panels |
| Raised surface | `#191C23` | Controls and elevated cards |
| Hover surface | `#2B241D` | Hovered controls |
| Border | `#303137` | Quiet dividers and outlines |
| Gold | `#F6B345` | Primary actions, selected states and section labels |
| Orange | `#ED6F26` | Secondary emphasis |
| Crimson | `#C43827` | Errors and destructive actions |
| Text | `#F5F6F9` | Primary content |
| Muted | `#9EA5B0` | Supporting content |
| Success | `#85B089` | Successful or connected states |

## Shared presentation layer

`phenoix-ui` is the shared presentation crate used by the application. It owns the colour tokens and reusable egui components:

- Global dark-theme application, consistent spacing, typography and surface elevations.
- Primary, secondary and destructive buttons with consistent control height and focus styling.
- Page headers, section labels and full-width separators.
- Status badges, icon buttons and an icon library drawn with vector primitives rather than font glyphs.
- Surface cards, metric cards, empty/loading/error states.
- Responsive column and card-width calculations shared by games, features, communities, destinations and the screenshot gallery.

Screen-specific code must use these shared components instead of inventing new colours, radii or interaction styles. Platform operations and domain state remain outside the presentation crate.

## Application shell

- Pinned, collapsible navigation rail. Hovering never changes its width.
- Main destinations: Launchpad, Games, Accounts, Communities and Destinations.
- Tool destinations: Process Monitor, Feature Library, Feature Configuration, Screenshot Vault, Diagnostics and Settings.
- Breadcrumb/page title, local search, quick actions and account shortcut.
- `Ctrl+K` opens the command palette; Escape closes the palette or Quick Actions.
- Collapsed navigation must expose a tooltip for every destination.
- The content area is vertically scrollable and must not force unnecessary horizontal scrolling.
- The minimum supported window size is 1024 × 680 logical pixels.
- The toolbar fills the usable content width rather than sizing itself to the intrinsic width of its controls.
- Card widths are derived from the actual available content width after navigation, padding and inter-card gaps are reserved. A card may not force horizontal scrolling.
- Launchpad uses its two-column dashboard only when there is enough logical width for both the main area and status rail; otherwise the status actions move into a compact strip.
- Catalogue and library cards use a vertical artwork-first layout with a 16:9 image frame, consistent metadata and wrapped actions.
- Roblox Discover categories remain selectable from a compact selector; all categories returned by Roblox remain available.
- Loading, empty and error states occupy stable content panels rather than allowing the page to collapse to a blank screen.
- Accounts, feature cards, community cards, gallery entries, diagnostics and quick actions wrap their controls instead of forcing a fixed-width row.

Search is local-only and covers saved Phoinex profiles, saved public experiences and built-in pages. It does not silently query Roblox's global catalogue.


## 1.2.0 implementation rules

- Navigation glyphs are vector-drawn and do not depend on the user's symbol font.
- Roblox experience titles and creator names are content, not layout constraints; they must wrap inside the card width.
- Roblox catalogue cards request the public 16:9 experience thumbnail by universe ID. The official square game icon is used only when a thumbnail is unavailable or fails to download.
- Image frames use a consistent 16:9 ratio and are fitted without stretching.
- Cards calculate their inner width after padding before placing images, titles, metadata or actions.
- All multi-action rows use wrapping layouts at narrow widths.
- The shared theme is applied centrally. Screen renderers must not reintroduce unrelated colours or fixed card widths.
- Windows desktop font fallback must be verified with Latin, Cyrillic, CJK and other scripts returned by Roblox. If the OS does not have a suitable font, the UI must keep layout intact and not substitute icon glyphs for text.

## Launchpad

The Launchpad is the application home, not a duplicate Games page. It prioritises:

- Official Roblox launch.
- Resume and saved public experiences.
- Account-link status.
- Verified Roblox Player process state.
- Quick access to important tools.

Do not fabricate friend presence, recommendations, game analytics, server status or process metrics.

## Games

Games has two distinct views:

- **Discover:** Roblox's live public Discover categories, keyword search, public player counts, Roblox-supplied artwork and pagination.
- **My Library:** locally saved public experiences, launch shortcuts and manual public place-ID entry.

Game details show local shortcut information and official Roblox links. Launch actions continue through the existing official launch broker. Private-server access codes are not accepted.

## Accounts

Accounts is OAuth-first. It distinguishes a Roblox identity linked through official OAuth from a local-only profile and from the separate login session used by Roblox Player.

- Public profile headshots are fetched asynchronously from Roblox's public avatar endpoint by numeric user ID; the UI keeps an initial-letter fallback and does not attach OAuth credentials to the request.
- Official Roblox OAuth 2.0 authorization-code flow with PKCE.
- Only `openid profile` scopes.
- Exact loopback callback: `http://localhost:3000/oauth/callback`.
- OAuth refresh tokens remain protected by current-user Windows DPAPI.
- Unlinking removes the Phoinex profile and its stored refresh token only after explicit confirmation.
- A linked Phoinex identity does not switch the account signed into Roblox Player.

## Feature Library and configuration

The Feature Library is a catalogue, not a long page containing every utility form. Each implemented tool opens its own workspace. Specification-only features remain clearly marked. Screenshot Vault and Crash Forensics open their dedicated destinations.

Feature Configuration preserves Base → Account → Game inheritance, schema validation, local JSON storage and bounded share codes. Configuration remains Phoinex-owned and is never written into Roblox files.

Imported packs are data-only. They are validated and never executed as code.

## Monitor, screenshots and diagnostics

- Process Monitor reports only metrics available through the verified, read-only Windows process path.
- FPS, frame time, in-game server ping and AFK state must not be invented.
- Screenshot Vault only indexes a user-selected folder, retains its existing traversal and image limits, renders at most 48 gallery entries per page, and never overwrites source images.
- Diagnostics remains opt-in and redacts credentials, identifiers and local paths.

## Destinations and communities

Roblox Marketplace, Creator Store, Messages and Communities open official destinations externally. Phoinex does not mirror marketplace listings or read, send or automate messages. Phoinex support links and user-managed bookmarks remain in Communities.

## Compatibility and integrity

A UI redesign must preserve the existing JSON stores, account metadata, OAuth vault, game-launch broker, process-monitor permissions, IPC, feature schemas, transaction journal, rollback and Windows integration.

Phoinex must not inject into Roblox, read or write Roblox process memory, patch client files, collect passwords or cookies, automate gameplay, or store private-server access codes.
