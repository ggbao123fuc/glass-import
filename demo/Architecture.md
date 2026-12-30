# Architecture

Glass is split into a tiny core and a thin native shell.

- **Vault** (`src/vault.rs`) — scan, safe paths, links, graph, search
- **Preview** (`src/preview.rs`) — Markdown and `[[wikilinks]]` rendered in egui
- **Shell** (`src/app.rs`) — panes, tabs, files, graph canvas
- **Agents** (`src/mcp.rs` + CLI) — same core, no GUI needed

## Core rules

- **Plain files win.** Everything is stored as `.md` with normal folders.
- **Atomic writes.** Save to a hidden sibling temp file, then rename.
- **One source of truth.** CLI, MCP and GUI call the same `vault` functions.
- **Lazy graph refresh.** Rebuild after edits settle or when disk changes arrive.

See [[Graph]] for link resolution and [[Agent Protocol]] for the tool surface. Back to [[Index]].
