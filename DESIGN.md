---
name: RepoDeck
description: Obsidian Liquid Glass design system (Concept 1) for RepoDeck v0.2.0 — cross-platform Pure Rust desktop workbench with integrated titlebar, smoked obsidian glass panels, Inter + JetBrains Mono typography, and luminous cyan/violet focus signals.
colors:
  obsidian-window: "#090b11"
  obsidian-strip: "rgba(15, 17, 24, 0.94)"
  obsidian-sidebar: "rgba(14, 16, 23, 0.92)"
  obsidian-well: "rgba(12, 14, 20, 0.96)"
  card-surface: "rgba(21, 24, 33, 0.92)"
  card-hover: "rgba(28, 32, 44, 0.96)"
  input-well: "rgba(9, 11, 16, 0.95)"
  pill-fill: "rgba(28, 31, 42, 0.92)"
  border-glass: "rgba(255, 255, 255, 0.11)"
  border-strong: "rgba(255, 255, 255, 0.18)"
  border-rim-top: "rgba(255, 255, 255, 0.22)"
  ink-primary: "#f2f5fc"
  ink-secondary: "#b4bccf"
  ink-muted: "#7c859b"
  ink-on-cyan: "#060c12"
  accent-cyan: "#2ed8f3"
  accent-cyan-soft: "#67e8f9"
  accent-teal: "#2dd4bf"
  accent-violet: "#8b5cf6"
  accent-violet-soft: "#a78bfa"
  status-amber: "#f5b83a"
  status-green: "#4ade80"
  status-rose: "#fb7185"
  syntax-keyword: "#b78bfa"
  syntax-type: "#38d9f5"
  syntax-function: "#60a5fa"
  syntax-string: "#e8c670"
  syntax-punct: "#8c96b0"
typography:
  title:
    fontFamily: "Inter, Thonburi, Leelawadee UI, Noto Sans Thai, system-ui, sans-serif"
    fontSize: "0.9375rem"
    fontWeight: 600
    lineHeight: 1.3
    letterSpacing: "-0.01em"
  body:
    fontFamily: "Inter, Thonburi, Leelawadee UI, Noto Sans Thai, system-ui, sans-serif"
    fontSize: "0.78125rem"
    fontWeight: 400
    lineHeight: 1.45
  label:
    fontFamily: "Inter, Thonburi, Leelawadee UI, Noto Sans Thai, system-ui, sans-serif"
    fontSize: "0.65625rem"
    fontWeight: 600
    lineHeight: 1.25
    letterSpacing: "0.04em"
  mono:
    fontFamily: "JetBrains Mono, Thonburi, Tahoma, Noto Sans Thai, ui-monospace, monospace"
    fontSize: "0.7625rem"
    fontWeight: 400
    lineHeight: 1.57
rounded:
  pane: "10px"
  card: "8px"
  control: "8px"
  segmented: "7px"
  pill: "9999px"
spacing:
  xs: "4px"
  sm: "6px"
  md: "10px"
  lg: "12px"
  xl: "14px"
components:
  button-primary-cta:
    backgroundColor: "{colors.accent-cyan}"
    textColor: "{colors.ink-on-cyan}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "28px"
    padding: "0 12px"
  button-glass:
    backgroundColor: "{colors.pill-fill}"
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    rounded: "{rounded.control}"
    height: "28px"
    padding: "0 10px"
  pill-version:
    textColor: "{colors.accent-violet-soft}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "2px 8px"
  pill-auto-reload:
    textColor: "{colors.accent-teal}"
    typography: "{typography.label}"
    rounded: "{rounded.pill}"
    padding: "3px 10px"
  card-project:
    backgroundColor: "{colors.card-surface}"
    textColor: "{colors.ink-secondary}"
    rounded: "{rounded.card}"
    padding: "9px 12px"
  card-project-selected:
    backgroundColor: "{colors.obsidian-well}"
    textColor: "{colors.ink-primary}"
    rounded: "{rounded.card}"
    padding: "9px 12px"
  input-search:
    backgroundColor: "{colors.input-well}"
    textColor: "{colors.ink-primary}"
    rounded: "{rounded.control}"
    padding: "7px 9px"
  tab-terminal-active:
    textColor: "{colors.ink-primary}"
    typography: "{typography.body}"
    height: "36px"
    padding: "0 14px"
---

# Design System: RepoDeck (Concept 1 — Obsidian Liquid Glass)

## Overview

**Creative North Star: "Obsidian Liquid Glass"**

RepoDeck `v0.2.0` is a cross-platform Pure Rust standalone developer workbench (`eframe`/`egui` + `portable-pty` + `vt100` + `rusqlite`) styled after **Concept 1** (`docs/mockups/concept-1-obsidian-liquid-glass.jpg`) and proven live in `examples/concept1_ui.rs` (`docs/mockups/concept1-greenfield-rust-capture.png`). Deep smoked-obsidian glass panes sit over a calm charcoal ground (`#090b11`) with subtle overhead specular bevels, razor-thin white-alpha borders (`1px`), and disciplined luminous cyan (`#2ed8f3`) and violet (`#8b5cf6`) signals reserved solely for active focus, primary triggers, and live AI telemetry.

Rather than relying on OS-specific backdrop blur APIs (`NSVisualEffectView` / Mica), visual richness stays consistent across **macOS, Windows, and Linux** through calibrated translucency (`DEFAULT_GLASS_OPACITY = 0.92`, user-tunable via the **Glass** menu popover and persisted in SQLite), a subtle top-edge specular gradient mesh, and sharp embedded typography.

**Key Characteristics:**
- Smoked obsidian hierarchy with zero blue-navy cast and crisp neutral readability.
- Single-row integrated titlebar across platforms (native macOS traffic lights inset `74px` left; compact window buttons on Windows/Linux).
- Embedded **Inter** UI sans and **JetBrains Mono** code/terminal monospace with OS Thai fallback in both families.
- Zero raw Unicode emojis anywhere in UI, icons, logs, or docs; all symbols are `1.4px`-stroke vector geometry (`egui::Painter`).
- Calm single-line `10px` rounded panes (`Code Preview` and `AI Terminal`) separated by generous `10px` breathing gutters.

## Colors

A dark volcanic-charcoal neutral ramp keeps text contrast high over long coding sessions, while electric cyan and soft violet act as sparse directional beacons.

### Primary & Signal Accents
- **Luminous Cyan** (`#2ed8f3`): Solid fill for the primary `+ New AI Terminal` CTA button (paired with dark ink `#060c12`), active project card border, active Activity Bar tile, active terminal tab underline (`1.8px`), and terminal block cursor.
- **Cyan Soft** (`#67e8f9`): Highlight border edge for the primary cyan CTA button.
- **Spectrum Teal** (`#2dd4bf`): Live `auto-reload` status pill inside the File Preview toolbar.
- **Electric Violet** (`#8b5cf6`): Filled pin icon on pinned active project cards and subtle `v0.2.0` brand badge tint.
- **Violet Soft** (`#a78bfa`): Label ink inside the `v0.2.0` version pill.

### Semantic & Syntax Accents
- **Dirty Amber** (`#f5b83a`): Uncommitted Git branch/dirty count (`main *7`) and explorer dirty file dot.
- **Success Green** (`#4ade80`): Terminal checkmark icons and `+lines` git diff additions.
- **Alert Rose** (`#fb7185`): `-lines` git diff deletions, exited PTY notice, missing-project warning, and hover Remove icon.
- **Rust Syntax Highlights:** Keywords (`#b78bfa`), types (`#38d9f5`), functions (`#60a5fa`), strings (`#e8c670`), punctuation (`#8c96b0`).

### Neutral Surfaces & Ink
- **Obsidian Window** (`#090b11`): Window backing ground beneath rounded inner panes, warmed subtly with faint corner cyan/violet ambient glows.
- **Top Strip** (`rgba(15, 17, 24, 0.94)`): Integrated `48px` command bar surface.
- **Sidebar Glass** (`rgba(14, 16, 23, 0.92)`): Far-left Activity Bar (`44px`) and unified Projects/Files sidebar (`240px`).
- **Well Surface** (`rgba(12, 14, 20, 0.96)`): Deep recessed interior for the rounded `10px` Code Preview and AI Terminal panes.
- **Card Surface** (`rgba(21, 24, 33, 0.92)`) / **Hover** (`rgba(28, 32, 44, 0.96)`): Unselected project cards with crisp hairline edges.
- **Input Well** (`rgba(9, 11, 16, 0.95)`): Recessed project search input box.
- **Pill Fill** (`rgba(28, 31, 42, 0.92)`): Unified surface for `Add / Scan Folder`, agent selector (`agy`), `Glass`, `TH`, and segmented `Edit | Save`.
- **Glass Borders:** `rgba(255, 255, 255, 0.11)` structural hairline, `rgba(255, 255, 255, 0.18)` interactive/pane border, and `rgba(255, 255, 255, 0.22)` top bevel specular line.
- **Ink Ramp:** Primary (`#f2f5fc`), Secondary (`#b4bccf`), Muted (`#7c859b`), Dark-on-Cyan (`#060c12`).

### Named Rules
**The One-Hero-CTA Rule.** Only the `+ New AI Terminal` action uses a solid luminous cyan fill (`#2ed8f3`) with dark ink (`#060c12`); all neighboring top-bar controls stay on muted obsidian pill fills so primary intent reads in under one second.

**The Cyan-Equals-Focus Rule.** Reserve bright `#2ed8f3` borders and `1.8px` underlines exclusively for the currently selected project card, active Activity Bar tab, active terminal tab, and live cursor.

## Typography

**UI Sans:** Embedded `Inter` (`assets/fonts/Inter-Regular.ttf`) paired with OS Thai fallback (`Thonburi.ttc` / `leelawui.ttf` / `NotoSansThai-Regular.ttf`) for crisp proportional clarity across English and Thai labels.

**Code & Terminal Monospace:** Embedded `JetBrains Mono` (`assets/fonts/JetBrainsMono-Regular.ttf`) paired with the same OS Thai fallback for razor-sharp code alignment, tabular counters, and VT100 terminal grids.

### Hierarchy
- **Brand Title** (semibold, `15px`, `#f2f5fc`): `RepoDeck` wordmark beside the hexagonal logo.
- **Section Heading** (semibold, `13px`, `#f2f5fc`): Sidebar header (`Projects`) paired with right-aligned monospace count (`26`).
- **Body / Controls / Project Name** (regular-semibold, `12px–12.5px`): Top-bar pills, project card names (wrapped full-width, never clipped), terminal tab titles.
- **Micro Labels** (semibold uppercase, `10px`, `#7c859b`): `PINNED` and `ALL PROJECTS` group headers with leading vector icons.
- **Badges & Git Telemetry** (medium monospace, `10.5px–11px`): `v0.2.0` pill, `main *7` dirty counts, `auto-reload` pill, elapsed media clocks.
- **Code & Terminal Grid** (`12.2px` JetBrains Mono, `19.2px–22px` line height): Syntax-highlighted file preview (right-aligned muted gutter numbers `1..32`, subtle line-14 active highlight) and live PTY terminal output.

## Layout

A clean integrated desktop workbench (`default 1280x800`, `min 960x620`) organized into four purposeful zones:

```text
+------------------------------------------------------------------------------+
| [o o o] Hex RepoDeck [v0.2.0]      [+ Scan] [agy v] [+ New AI Term] [Glass] [TH] |
+----+------------------+-----------------------------------+------------------+
| [] | Projects      26 | [file] divewithbear/src/app.rs    | [d-agy x][R-c x] |
| [] | [Search...]      |       [Edit|Save] [auto-reload] R |                  |
|    | PINNED           |  1 use std::sync::Arc;            | [Agent Session]  |
|    | [divewithbear *] |  2 use tokio::sync::Mutex;        | v Analyzed 12    |
|    | ALL PROJECTS     |  ...                              | git diff +24 -6  |
|    | [affiliate...]   |                                   | > running... []  |
+----+------------------+-----------------------------------+------------------+
```

- **Top Command Strip (`48px` exact):** Integrated drag region on empty space; `74px` left inset on macOS for native traffic lights; unified `28px`-tall controls right-aligned with `7px` spacing.
- **Far-Left Activity Bar (`44px` exact):** Vertical stack of 2 crisp icon buttons (`Projects` / `Files`) toggling the single unified side panel.
- **Unified Side Panel (`default 240px`, resizable down to `120px`):** Switches cleanly between the **Projects** card list and the lazy **File Explorer** tree (with right-aligned amber dirty dots).
- **Split Central Workspace (`60% / 40%`, `10px` outer margin & `10px` center gutter):**
  - **Left (`~60%`):** Rounded `10px` Code / Markdown / Media / 3D Model Preview & Editor well with flush full-width header toolbar.
  - **Right (`~40%`):** Rounded `10px` docked AI Terminal panel with seamless `36px` top tab strip and live colored PTY grid below.

## Elevation & Depth

RepoDeck avoids muddy drop shadows in favor of **tonal obsidian layering + `1px` specular glass edges**.

- **Layer 0 (Ground):** `#090b11` window canvas with subtle low-alpha cyan/violet corner warmth.
- **Layer 1 (Chrome):** Top Strip (`rgba(15,17,24,0.94)`), Activity Bar, and Sidebar (`rgba(14,16,23,0.92)`), each topped by a soft vertical specular sheen mesh fading from translucent white (`alpha ~22/255`) down to transparent over `36%` height (`max 88px`) plus a `1px` top bevel rim (`rgba(255,255,255,0.22)`).
- **Layer 2 (Recessed Wells & Cards):** Code Preview and Terminal wells (`rgba(12,14,20,0.96)`) framed with single `1px` `border-strong` edges; unselected project cards (`rgba(21,24,33,0.92)`); recessed search box (`rgba(9,11,16,0.95)`).
- **Active Focus Halo:** Selected project card carries a `1.3px` `#2ed8f3` border plus a subtle `2px` outer rim (`rgba(46,216,243,0.18)`).

### Named Rules
**The Single-Edge Rule.** Elevate each pane once using a crisp `1px` hairline border and top specular sheen—never stack a heavy box shadow underneath a `1px` border.

## Shapes

- **Primary Workspace Panes (Code Preview, AI Terminal):** Gently rounded `10px` outer corners (`CornerRadius::same(10)`), with top header bars matching top radii (`nw: 10, ne: 10, sw: 0, se: 0`).
- **Cards & Toolbar Controls:** `8px` radius across project cards, search input, Activity Bar active tile, `Add / Scan Folder`, agent picker, `+ New AI Terminal`, `Glass`, and `TH`.
- **Segmented Control (`Edit | Save`):** `7px` outer pill frame containing flush inner segments (`6px` outer corner radii, `0px` inner seam).
- **Status Pills (`v0.2.0`, `auto-reload`, live terminal count):** Full capsule (`9999px` / `CornerRadius::same(99)`).
- **Brand & Dock Icon (`assets/brand-logo.svg`):** Standard macOS squircle filling `~82%` of the `1024x1024` canvas (`rx=196`), dark obsidian gradient fill, violet-to-blue-to-cyan gradient rim, geometric hexagon prism with subtle cube ribs, and glowing cyan core node. Shared verbatim between the Top Bar mark and `AppIcon.icns`.

## Components

- **Top Command Strip Controls:** All share `28px` height, `8px` radius, and `1px` border. `Add / Scan Folder` places `FolderPlus` inside left; `agy` picker sits in a matching borderless-inner frame; `+ New AI Terminal` uses solid cyan `#2ed8f3` + dark `#060c12` text; `Glass` opens the persistent Opacity/Gloss slider popover; `TH`/`EN` toggles bilingual UI live.
- **Activity Bar Tabs:** `30x30px` hit targets (`8px` radius). Active tab renders `rgba(46,216,243,0.13)` fill, `1px` `#2ed8f3` border, and `#2ed8f3` vector stroke; inactive renders muted `#7c859b` with subtle white-alpha hover wash.
- **Project Card:** Compact `9px 12px` padding, `8px` radius, `6px` gap. Top row gives the project name 100% width with `.wrap()` (never truncated or clipped). Bottom row pairs the Git branch/dirty icon+count (left) with `Pin`/`PinOff` and hover-revealed `Trash` remove button (right). Selected card upgrades to cyan border + soft cyan tint + filled violet pin.
- **File Preview Toolbar:** Full-width `40px` flush bar with `FileCode` icon + shortened 3-segment breadcrumb (`project / src / app.rs`), segmented `Edit | Save` pill (Save lights up solid `#2ed8f3` when dirty), capsule teal `auto-reload` pill, and `Refresh` icon. Empty state hides reload clutter and centers a calm `FileCode` mark + hint.
- **Terminal Seamless Tab Strip:** Fixed `36px` (or compact `28px`) single-row strip flush inside the top of the rounded terminal pane—no boxed pill-inside-box double borders. Active tab gets subtle cyan wash (`rgba(46,216,243,0.07)`) + crisp `1.8px` bottom cyan underline; thin `1px` vertical dividers separate tabs; inline `×` closes each tab immediately; `+` button opens another tab inside the same right-hand panel.
- **Rich Media & 3D Preview Controls:** Aspect-fit Image viewer with pixel/byte metadata; Audio & Video player cards with `Play`/`Pause`, seek scrubber, live monospace timer, Mute toggle, and SQLite-persisted volume slider; `.obj` 3D Model Viewer supporting drag-to-orbit, scroll-to-zoom, `Wireframe`/`Shaded`, and `Reset`.
- **Vector Icon Set (`src/ui/icons.rs`):** Crisp `1.4px–1.5px` stroke painter icons (`Layers`, `Folder`, `FolderOpen`, `FolderPlus`, `Search`, `Pin`, `PinOff`, `GitBranch`, `FileCode`, `FileText`, `ChevronRight`, `ChevronDown`, `Refresh`, `Terminal`, `ExternalLink`, `Copy`, `Close`, `Trash`, `AlertTriangle`, `Play`, `Pause`, `Volume`, `VolumeMute`, `Cube`).

## Do's and Don'ts

### Do:
- **Do** keep every surface on the neutral smoked-obsidian ramp (`#090b11` to `#1c1f2a`) with `1px` white-alpha hairlines (`rgba(255,255,255,0.11)`–`0.18`).
- **Do** embed `Inter` and `JetBrains Mono` ahead of OS Thai fallback fonts so English and Thai render cleanly on every platform.
- **Do** keep all Top Command Strip controls aligned at uniform `28px` height and `8px` radius, with icons placed cleanly *inside* buttons.
- **Do** use pure vector geometry (`egui::Painter`) for every icon and keep `assets/brand-logo.svg` in sync with `AppIcon.icns`.
- **Do** preserve full-width `.wrap()` on project card names and bounded `max_width` / fixed tab-strip height so panels resize cleanly without clipping or pushing content off-screen.
- **Do** pass `TERM=xterm-256color`, `COLORTERM=truecolor`, and `CLICOLOR=1` to every PTY session so CLI colors match the design.

### Don't:
- **Don't** reintroduce blue-navy casts, thick neon outer borders, or duplicate OS titlebars above the Top Command Strip.
- **Don't** nest bordered pills inside bordered tab strips (no double-boxed chrome).
- **Don't** use raw Unicode emojis in UI labels, buttons, status badges, logs, or docs.
- **Don't** block the UI frame thread on `git status`, directory recursion, large file reads, or PTY I/O.
- **Don't** overwrite unsaved user edits during the 1s `auto-reload` poll.
- **Don't** display version numbers above `v0.2.0` until formally released.
