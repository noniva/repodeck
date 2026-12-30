# RepoDeck

Lightweight native Rust desktop workbench for managing local repositories, rich file previews, and multi-session AI CLI terminals on macOS, Windows, and Linux.

Built with `eframe` / `egui`, `portable-pty`, `vt100`, `rusqlite`, and `glow` OpenGL — single standalone binary, local-first storage, no background server.

## Features

- **Project Sidebar:** Pin favorite repos, live search, background Git branch and dirty-file badges, and live AI agent `Running` / `Done` status indicators (with `Off`, `Eco`, and `Orbit` glow animation modes plus macOS Dock status badge).
- **Lazy File Explorer:** Displays all files including dotfiles, drag-and-drop move, inline create/rename/delete, right-click **Reveal in Finder / Explorer**, and clipboard **Paste** for copied files, folders, and screenshots (right-click or `Cmd+V` / `Ctrl+V`).
- **Rich File Preview & Editor:** Syntax-highlighted code and Markdown preview with pinned file tabs, **Word wrap** toggle (with aligned wrapped line numbers), Thai text shaping and editing support, Image/Audio/Video playback, and hardware-accelerated OpenGL PBR `.glb` and `.obj` 3D model preview. Files over 1 MB show a warning with an **Open** button for external viewers.
- **Multi-Tab AI Terminal:** Embedded `portable-pty` + `vt100` terminals supporting Claude Code, Codex CLI, Antigravity (`agy`), Gemini CLI, OpenCode, or plain shell (falls back to shell if the CLI is missing). Includes lazy session restore on click, UTF-8 locale defaults, clickable file paths and URLs, screenshot/file drag and paste, auto-docking File Preview into the leftmost terminal tab when narrow, scrollback drag-selection with edge auto-scroll, and a persistent expand-left / restore-split toggle.
- **Display Settings & i18n:** Obsidian Liquid Glass panel styling with live Opacity, Gloss, Glow animations (`Off` / `Eco` / `Orbit`), Word wrap controls, and bilingual English / Thai UI.

## Build & Run

Requires a recent stable Rust toolchain (Edition 2021).

```bash
# Run unit tests
cargo test --lib

# Build and run release binary
cargo run --release
```

On macOS, the release binary can be packaged into `target/release/RepoDeck.app` (with `Contents/Info.plist` version matching `Cargo.toml`) and ad-hoc signed with `codesign --force --deep --sign - target/release/RepoDeck.app`.

## Configuration & Local Data

- **SQLite state:** Stored locally at `~/.repodeck/repodeck.db` (override with `REPODECK_DB_PATH`). No telemetry or remote server is used.
- **Optional project card metadata:** Place a `.project-switcher.json` file at a repository root to customize its display name, icon, accent color, tags, and note:

```json
{
  "displayName": "RepoDeck",
  "icon": "assets/app-icon.png",
  "color": "#2ED8F3",
  "tags": ["Active", "Rust", "Desktop", "AI"],
  "note": "Pure Rust desktop workbench for managing repositories, file previews, and AI terminals."
}
```

## License

MIT License — see [LICENSE](LICENSE).
