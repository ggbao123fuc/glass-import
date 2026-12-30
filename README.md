# Glass

A fast, content-first Markdown vault editor with a stark black + white native UI, a linked-note graph, split panes, and first-class agent access. One small Rust binary; no Electron, no webview, no Node.

```
◆ glass   demo   [Files] [+ Note]          saved   Split  Edit Read  Graph
┌ Files ─────┐┌ Index ×  Architecture ×  + ─────────────────────────────┐
│ Filter ... ││                                                         │
│ Index      ││  Glass                                                  │
│ Architecture││  A fast, content-first Markdown vault ...              │
│ Graph      ││  ...                                                    │
└────────────┘└─────────────────────────────────────────────────────────┘
```

## What you get

- **Clean black + white UI.** Pure grayscale: black canvas, white ink, thin hairline dividers, no accent hue. One 38 px top bar, a collapsible Files panel, and the page. The sidebar is hidden with `Ctrl+B`; the graph has no permanent chrome.
- **Edit and Read modes** per pane. Notes open in Read for a content-first view; `Ctrl+E` toggles to Edit. Read renders headings, emphasis, code, quotes, lists, task lists, rules, clickable wikilinks and backlinks.
- **Tabs and side-by-side panes.** `Ctrl+\` splits. Each pane has its own tabs, mode and scroll position. `Shift+click` a file to open it in the other pane.
- **A graph that stays readable.** Force-directed layout, folder-tinted grayscale palette, filter dimming, a **Local** view (active note + direct neighbors), hover details, click-to-open. Works for `[[wikilinks]]`, `[[Note|alias]]`, `[[Folder/Note]]`, and local `[text](Note.md)` links. Links in code are ignored. Clicking an unresolved link creates the note.
- **Monochrome CLI.** Plain text, no ANSI colors or decoration, deterministic for pipes and agents.
- **Agent-friendly by construction.** Every vault operation is available as a CLI command and as a stdio **MCP server** with six tools. Agents never need to script the GUI.
- **Low-footprint.** Native GPU rendering with egui/glow. Only open notes live in memory; the rest are indexed as paths + mtimes.
- **Safe saves.** Atomic temp-file + rename writes, auto-save while typing, save on tab close and window exit, and auto-reload when an agent edits a clean note on disk.

## Quick start

```bash
cargo build --release
./target/release/glass --vault demo          # or: ./target/release/glass demo
```

First build compiles egui/eframe and takes a few minutes; rebuilds are quick. Linux needs a working Wayland or X11 session with OpenGL (Mesa is fine).

## GUI keys

| Keys | Action |
| --- | --- |
| `Ctrl+S` | Save dirty notes now |
| `Ctrl+E` | Toggle Edit / Read for the active pane |
| `Ctrl+B` | Show/hide Files |
| `Ctrl+G` | Toggle graph |
| `Ctrl+P` | Focus note filter (fuzzy title/path match, `Enter` opens the top hit) |
| `Ctrl+N` | New note in the active pane |
| `Ctrl+W` | Close the active tab |
| `Ctrl+\` | Split / unsplit panes |

In the graph: scroll to zoom, drag to pan, click a node to open it. In Read mode, click any wikilink or backlink.

Edits save after 650 ms of idle typing, or after 4 s of continuous typing, whichever comes first. The GUI polls the vault every 2 s and reloads clean open notes changed by another program.

## CLI

Flags (`--vault DIR`, `--json`) can go before or after the command.

```bash
glass --vault demo list --json
glass --vault demo read Index
glass --vault demo search "atomic" --json
glass --vault demo write Inbox/Note --content "Hello [[Index]]" --append
printf 'from stdin\n' | glass --vault demo write Inbox/Note
glass --vault demo new "Meeting notes"
glass --vault demo graph --json
glass --vault demo links Graph --json
glass --vault demo backlinks Index
glass --vault demo open Graph
glass --vault demo mcp
```

Notes are vault-relative; `.md` is optional. Hidden path segments and `..` traversal are rejected. Writes create parent folders.

## MCP (for Pi, Claude, Codex, and other agents)

Point any MCP client at `glass --vault <vault> mcp` over stdio. Example client config:

```json
{
  "mcpServers": {
    "glass": {
      "command": "/absolute/path/to/glass",
      "args": ["--vault", "/absolute/path/to/vault", "mcp"]
    }
  }
}
```

Tools:

| Tool | Arguments | Result |
| --- | --- | --- |
| `list_notes` | — | vault-relative paths, one per line |
| `read_note` | `path` | full Markdown |
| `write_note` | `path`, `content`, `mode?` | creates/overwrites or appends (`mode: "append"`) |
| `search_notes` | `query`, `limit?` | `path:line: text` hits |
| `get_links` | `path` | JSON `{note, outgoing, backlinks, unresolved}` |
| `get_graph` | — | JSON `{nodes, edges, unresolved}` |

`initialize`, `tools/list`, `tools/call` and `ping` are supported. Notifications get no response. Tool failures come back as MCP tool results with `isError: true`; unknown methods are JSON-RPC `-32601`.

## Vault format

- Any folder of `.md` files. Subfolders are listed as `Folder/Note.md`.
- `.obsidian/`, `.git/`, `.trash/`, `node_modules/`, `target/` and hidden files/folders are skipped.
- Link resolution order: relative to the source folder, then vault-root path, then note title. First match in title-sorted order wins for duplicate titles.
- Only Markdown notes are indexed. Images/attachments and tables are not rendered in v0.1 (raw table text still shows; attachment links are ignored as unresolved unless they point to a note).

## Design, limits, next steps

- Decision record and alternatives: [`docs/RESEARCH.md`](docs/RESEARCH.md)
- Current measured footprint, test evidence, and prioritized next tasks: [`HANDOFF.md`](HANDOFF.md)
- Agent contributor guide: [`AGENTS.md`](AGENTS.md)

Short version of limits: no file rename/delete UI yet, no attachments/images, no table renderer, no file watcher (2 s poll instead), force layout becomes a circle above 400 notes, and there is no encryption/sync. The vault is plain files, so git is the sync story.

## License

MIT
