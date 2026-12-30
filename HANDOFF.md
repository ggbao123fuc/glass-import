# HANDOFF

Last updated: 2026-12-30 · v0.1.0 MVP, verified and ready for the next agent.

## State

Glass is a working, self-contained Rust Markdown vault editor: native egui/glow GUI, CLI, and stdio MCP server sharing one core. No Electron/webview/Node. 4.1k lines of Rust total.

Shipped in this session:

- Core vault layer: scan, safe vault-relative paths, atomic save, wikilink + Markdown link extraction/resolution, backlinks, graph, fuzzy title search, line search.
- Visual identity: pure black + white (grayscale) theme, including the graph (gray edges, grayscale folder shades, white selection ring) and preview headings/links; no accent hue anywhere. CLI output is plain monochrome text already (no ANSI codes).
- GUI: pure black + white (grayscale) theme, 38 px top bar, collapsible Files sidebar (236 px), 1–2 side-by-side panes with tabs, per-pane Read/Edit mode and scroll, auto-save (650 ms idle / 4 s continuous), disk polling (2 s), centered content column (860 px), rendered Markdown preview (headings, emphasis, code blocks, inline code, quotes, ordered/unordered/task lists, rules, links, backlinks), custom force-directed graph (All/Local, filter dimming, hover, click-to-open, folder tint).
- Notes now open in **Read** mode by default (content-first); new notes (`+ Note`, `Ctrl+N`) open in Edit mode. Wikilinks render resolved as underlined white and unresolved as plain gray (click creates the note). Adjacent text events are merged before wikilink detection so pulldown-cmark bracket splitting does not leak `[[...]]`.
- CLI: `gui`, `open`, `list/ls`, `read/cat`, `write` (content/stdin/append), `new`, `search/grep`, `graph`, `links`, `backlinks`, `mcp`, `help`, `version`.
- MCP stdio server: `list_notes`, `read_note`, `write_note`, `search_notes`, `get_links`, `get_graph`.
- Docs: `README.md`, `AGENTS.md`, `docs/RESEARCH.md`, `demo/` vault (7 notes), screenshots in `docs/screenshots/` and `demo-screenshot.png`.
- Internal test hooks in `src/app.rs`: `GLASS_START` (`graph`, `read`, `split`) and `GLASS_SHOT=<path.ppm>` (request a framebuffer screenshot after 2 frames, write RGB PPM, exit 0). They only fire when the env vars are set; see `AGENTS.md`.

## Verification (exact commands + results)

```bash
cargo fmt --check                         # clean
cargo test                                # 6 unit (vault 4, preview 2) + 2 integration (tests/cli.rs): all pass
cargo build --release                     # 35.4 s; target/release/glass = 5,769,720 bytes (5.6 MiB)
./target/release/glass --version          # glass 0.1.0
./target/release/glass --vault demo list | wc -l                 # 7
./target/release/glass --vault demo graph                        # 7 notes, 22 links, 1 unresolved
./target/release/glass --vault demo backlinks Index              # 6 backlinks listed
```

Visual verification used the headless hook because the KDE Wayland session on this machine is locked (`LockedHint=yes`); normal windows are created iconic/hidden and external capture only returns the lock screen. The eframe `__screenshot` feature itself read all-zero pixels there, so `GLASS_SHOT` uses `Context::request_screenshot` before buffer swap instead:

```bash
GLASS_SHOT=/tmp/opencode/shot.ppm ./target/release/glass --vault demo
GLASS_START=graph GLASS_SHOT=/tmp/opencode/graph.ppm ./target/release/glass --vault demo
GLASS_START=split GLASS_SHOT=/tmp/opencode/split.ppm ./target/release/glass --vault demo
GLASS_SHOT=/tmp/opencode/ideas.ppm ./target/release/glass --vault demo open Ideas
GLASS_SHOT=/tmp/opencode/gnote.ppm ./target/release/glass --vault demo open Graph
python3 -c "from PIL import Image; Image.open('/tmp/opencode/shot.ppm').save('/tmp/opencode/shot.png')"
```

Checked visually: default Read view (`Index`), Edit view, Graph, Split, unresolved wikilink (`Ideas`), unresolved-vs-resolved styling, backlinks list (`Graph`). Screenshots shipped: `docs/screenshots/read.png` (102 KB), `graph.png` (59 KB), `split.png` (155 KB), `demo-screenshot.png` (102 KB). Interactive mouse/keyboard behavior was not manually exercised because of the lock; it relies on existing egui wiring plus the passing CLI/MCP tests. UI changes should be re-checked with `GLASS_SHOT` once the session is unlocked.

## Measured footprint

Environment: CachyOS/Arch, release profile (`opt-level="z"`, LTO, codegen-units=1, panic=abort, strip), warm page cache, `/tmp` tmpfs + `/home` SSD. GUI under the locked session; RSS includes Mesa/OpenGL driver overhead (5 threads).

| Metric | Result |
| --- | --- |
| Release binary (monochrome build) | 5,769,720 bytes (5.6 MiB) |
| GUI RSS, demo Read (idle 4 s) | 66.5 MB (HWM 67.7 MB) |
| GUI RSS, demo Graph | 65.8 MB (HWM 67.3 MB) |
| GUI RSS, 500-note vault, Graph | 67.3 MB (HWM 68.7 MB) |
| MCP server idle RSS | 4.4 MB |
| CLI `demo list`, 100 launches (median of 5) | 66.7 ms total (~0.67 ms/launch) |
| 500-note `graph --json` | 6.8 ms median (cold first run 40.7 ms) |
| 500-note `search Note499` | 2.6 ms median |
| 500-note `list` | 1.4 ms median |
| First clean release build (local) | ~2 min 08 s |

Memory scales gently: +~1.5 MB for 500 indexed notes vs the 7-note demo.

## Known limits

- No rename/delete/move UI or CLI yet; only create/read/write/append.
- No image/attachment preview, drag-drop, or table renderer (raw table text shows in Edit; HTML is shown as plain text). External HTTP(S)/mailto links render as accent text but do nothing on click.
- `#heading` anchors open the target note but do not scroll to the heading.
- No in-note find/replace and no true modal quick-switcher; `Ctrl+P` focuses the sidebar filter (fuzzy title/path, `Enter` opens top hit).
- Disk sync is a 2 s poll in `app.rs::poll_disk`, not an OS watcher. Clean open notes reload; a dirty buffer is never overwritten by external changes and its next save wins (no merge prompt).
- Force layout is deterministic and runs up to 150/85/40 iterations for ≤400 nodes; above 400 nodes it falls back to a circle layout (no warning shown).
- GUI needs a Wayland/X11 session with OpenGL; CLI and MCP run headless.
- Single window, one vault per process, no encryption/sync/settings. Theme is fixed monochrome black/white; CLI output is plain text with no ANSI color.
- Git repo is initialized on `main` with a local commit only. No GitHub/GitLab remote was pushed: `gh`/`glab` are not installed and no credentials are present.
- `rustfmt` was installed via `rustup component add rustfmt` during this session; code is formatted.

## Next tasks (priority order)

1. **Vault mutations + CLI/MCP parity.** Add `rename` / `move` / `delete` (safe atomic paths, update wikilinks optionally) in `src/vault.rs` + unit tests, expose in `src/main.rs`, `src/mcp.rs`, `src/app.rs`, and add CLI/MCP cases in `tests/cli.rs`.
2. **Watch + conflict UX.** Replace/augment `poll_disk` (`src/app.rs`) with a lightweight watcher or shorter adaptive polling, and add a non-blocking conflict indicator when an externally changed note has a dirty buffer.
3. **Preview coverage.** Tables, images/attachments (render inside preview; open attachments via `xdg-open`/`std::process::Command`), real external-link opening, and heading-anchor scrolling in `src/preview.rs` + `src/app.rs` (and expose snippets/headings in `src/vault.rs` if needed).
4. **Navigation polish.** Real quick-switcher overlay with keyboard selection, in-note search, and Escape/focus behavior for the filter; all in `src/app.rs`.
5. **Scale + distribution.** Benchmark 5k-note vault (scan/graph/GUI memory), tune `vault.rs` graph/link loops if needed, add CI (`cargo fmt --check`, `cargo test`, `cargo build --release`) and push to a remote once credentials are available.

## Key files

- `src/vault.rs` — core, no GUI; unit tests at bottom.
- `src/preview.rs` — Markdown + wikilink preview; `merge_runs` unit tests.
- `src/app.rs` — egui app, panes/tabs, graph view, autosave, disk poll, `GLASS_START` / `GLASS_SHOT`.
- `src/main.rs` — arg parsing, CLI commands, GUI launcher.
- `src/mcp.rs` — stdio JSON-RPC MCP server.
- `src/theme.rs` — palette/style/content column.
- `tests/cli.rs` — real-binary CLI + MCP tests.
- `README.md`, `AGENTS.md`, `docs/RESEARCH.md` — user docs, contributor invariants, design record.
