# Research & decisions

Goal: an Obsidian-style Markdown editor that is extremely fast and resource-light, content-focused, agent-friendly, and maintainable by future agents. Written in Rust.

## UI stack comparison

| Option | Startup / idle RAM (expected) | Binary / deps | Content rendering | Verdict |
| --- | --- | --- | --- | --- |
| Electron + CodeMirror | ~1 s / 150–300 MB | 100+ MB runtime | Excellent via web | Rejected: exactly the weight we are avoiding |
| Tauri (system webview) | ~0.5–1 s / 80–150 MB | ~10–20 MB + WebKitGTK | Excellent via web | Rejected: WebKitGTK runtime variance, IPC complexity, still a browser engine |
| GTK4 + WebKit (or source view) | ~0.3–0.8 s / 60–120 MB | system libs | Good | Viable, but more C/GTK glue and WebKit for rich Markdown; graph needs custom drawing |
| egui / eframe (glow) | **Fast / tens of MB** | **one binary**, no system toolkit runtime beyond GL/Wayland/X11 | Immediate-mode widgets | **Chosen** |
| iced / GPUI | similar | fewer mature text/markdown widgets | custom | More work for equal result |

Chosen: **eframe 0.38 + egui 0.38 with the glow (OpenGL) renderer**, Wayland + X11, built-in fonts. It is pure Rust, has a mature multiline text editor, supports custom painting for the graph, and produces a single self-contained binary. Wgpu was rejected as a heavier dependency for a 2D text app.

## Markdown + links

- `pulldown-cmark` parses CommonMark. Events are mapped straight to egui widgets; no HTML intermediate and no web engine.
- Obsidian wikilinks are not CommonMark, so link extraction is a small purpose-built scanner in `vault.rs`. It masks fenced and inline code first, then extracts `[[...]]` and local Markdown links.
- The scanner returns raw targets; a resolver maps them to note paths (relative folder → vault path → title, case-insensitive). Graph, preview and CLI all share the resolver.
- Tables/images/HTML are deliberately not rendered in v0.1; preview shows paragraph text for unsupported blocks. Keep the MVP small.

## Graph

- Graph model lives in the core (`vault::build_graph`), not the UI, so CLI/MCP return the same edges.
- Layout: deterministic seeded force-directed simulation in normalized coordinates, 150/85/40 iterations for up to 60/180/400 nodes. Above 400 nodes it uses a circle (O(n) draw; O(n²) layout would stall). Upgrade path if needed: Barnes–Hut or precomputed layout cache keyed by a graph hash.
- "Better than Obsidian" here means less hairball, not more knobs: **Local** one-hop view, fuzzy filter dimming, folder-tinted nodes, degree-scaled radius, neighbor highlighting, unresolved-link count, and zero extra side panels.

## Editor state & memory

- Only opened notes are held in memory (`docs: HashMap<path, Doc>`), each with current text + last saved text + mtime. Dirty state is derived (`content != saved`), so there is no stale flag.
- The vault index holds only `path`, `title`, `mtime`. Graph rebuild re-reads closed notes lazily; for typical vaults (tens to low hundreds of notes) that is sub-millisecond to low-milliseconds, and it avoids keeping every note in RAM. Cache hook if vaults get huge: content hash + parsed links.
- Save policy: idle 650 ms or continuous 4 s; plus `Ctrl+S`, tab close, window close/exit. Writes are atomic (sibling temp + rename). No data-loss-prone "save on timer only".
- External edits: 2 s polling of metadata (cheap) instead of a watcher crate; clean docs reload, dirty docs are preserved. A correct file watcher is roadmap if polling shows up in profiles.

## Agent friendliness

- Model Context Protocol over stdio, implemented by hand with `serde_json` (about 200 lines) instead of an SDK. Six tools cover the read/search/write/link loop.
- CLI mirrors the same operations for shells, scripts and agents without MCP. `--json` gives compact machine-readable output.
- Same core functions (no GUI dependencies) power GUI, CLI and MCP. Rust's module split makes that enforceable: `vault.rs` imports no egui.

## Dependency budget

- `eframe` (egui, glow, winit, image, etc.) — the UI.
- `pulldown-cmark` — Markdown parser.
- `serde_json` — CLI JSON + MCP.
- No filesystem watcher, no fuzzy-matcher crate, no clap, no async runtime, no HTTP server, no icon/font assets.

## Release profile

`opt-level = "z"`, LTO, one codegen unit, abort on panic, symbols stripped: smaller binary and fewer pages touched. If graph interaction on very large vaults ever needs it, raise to `opt-level = 3` first and re-measure.
