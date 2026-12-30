# AGENTS.md — working on Glass

This file is for future coding agents (Pi, Claude, Codex, etc.). Read `HANDOFF.md` for the current state and next tasks.

## Commands

```bash
cargo test                 # unit + CLI/MCP integration tests
cargo check                # fast type check
cargo build --release      # target/release/glass
cargo fmt                  # format before committing
```

Manual smoke tests use the demo vault: `./target/release/glass --vault demo`.

## Project map

| Path | Role |
| --- | --- |
| `src/vault.rs` | **Core, no GUI.** Scan, path normalization, atomic save, link extraction/resolution, graph, search, fuzzy score. Unit tests at bottom. |
| `src/preview.rs` | Markdown + wikilink preview renderer for egui. |
| `src/app.rs` | egui app: theme wiring, top bar, sidebar, panes/tabs, editor, graph view, auto-save and disk polling. |
| `src/theme.rs` | Palette constants, egui style, centered content column helper. |
| `src/mcp.rs` | Stdio MCP server (JSON-RPC 2.0, tools). |
| `src/main.rs` | Argument parsing, GUI launcher, CLI commands. |
| `tests/cli.rs` | End-to-end tests of the built binary: CLI round-trip and MCP stdio session. |
| `demo/` | Example vault with links for manual and visual checks. |
| `demo-screenshot.png` | Captured UI (if present) for quick visual reference. |

## Invariants (do not break)

1. **`vault.rs` stays free of egui/eframe.** CLI and MCP must run without a display.
2. **Vault boundary.** `normalize_rel` must keep rejecting `..`, absolute-ish hidden segments, and hidden path components; hidden files/folders are not indexed. Writes must remain atomic (`save`).
3. **No data loss.** Dirty buffers save on auto-save, tab close, window close and `on_exit`. If saving fails, keep the dirty buffer; never delete it.
4. **Agents use the same core.** Any new vault operation should be callable from GUI, CLI and (where it makes sense) MCP, in that order of implementation.
5. **Keep the UI quiet.** Pure grayscale black/white palette only (no hue), no permanent extra bars or modal-first flows, sidebar hidden with one key, content column max ~900 px.
6. **Dependency budget.** Ask whether std or an existing dependency can do it before adding a crate. No async runtime, web server, watcher crate, or CSS/JS assets.
7. **Respect the release profile** (`opt-level = "z"`, LTO, strip). Re-measure binary size and RAM in `HANDOFF.md` after adding dependencies.

## Testing expectations

- Core logic change → add/extend a unit test in `vault.rs`.
- CLI/MCP change → extend `tests/cli.rs` (it runs the real binary).
- UI change → `cargo check`, then verify visually. On this machine the desktop session may be locked, so use the built-in headless screenshot hook: `GLASS_START=read,split GLASS_SHOT=/tmp/opencode/shot.ppm ./target/release/glass --vault demo` (after 2 frames it writes an RGB PPM and exits; convert with `python3 -c "from PIL import Image; Image.open('/tmp/opencode/shot.ppm').save('/tmp/opencode/shot.png')"`). `GLASS_START` accepts comma-separated `graph`, `read`, `split`; the hook also works with `open <note>`. It only activates when `GLASS_SHOT` is set, so normal launches are unaffected.
- Run `cargo test` before every commit.

## Code style

- Rust 2021, `rustfmt` defaults.
- Comments: only non-obvious "why"; no commented-out code.
- UI strings are short and lowercase-ish; no emoji (bundled fonts lack most).
- Use the palette constants in `theme.rs`; no hard-coded arbitrary colors except existing alpha overlays in graph.
- Known shortcuts are marked `// shortcut: <limit>, <when to upgrade>`.

## Handoff protocol

Update `HANDOFF.md` when you finish a work session: what changed, exact verification commands + results, measured footprint, known limits, next 3–5 tasks with file pointers. Do not rely on chat history.
