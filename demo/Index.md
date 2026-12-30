# Glass

A **fast, content-first** Markdown vault with a black + purple UI, wikilink graph, split panes, and an agent-friendly CLI + MCP server.

> Less chrome, more thinking. The editor is the page.

## Start here

- [[Architecture]] — how the whole thing fits in a small Rust binary
- [[Graph]] — links, backlinks, and the force-directed map
- [[Editor]] — shortcuts and the everyday workflow
- [[Agent Protocol]] — how AI agents read and write this vault
- [[Journal/2026-12-30|Today's journal]] — a note in a folder

## Why it stays light

1. Native **egui/glow** rendering in Rust. No Electron, no webview, no Node.
2. The link graph and search reuse the same core as the CLI and MCP server.
3. Notes are plain `.md` files. Your vault works with or without Glass.

## Try it

- Press `Ctrl+G` to open the graph, then click a node.
- Press `Ctrl+E` to switch between **Edit** and **Read**.
- Press `Ctrl+\` to open a second pane, then `Shift+click` a file to put it beside this one.

```rust
let graph = build_graph(&notes);
println!("{} links", graph.edges.len());
```

- [x] Open the demo vault
- [x] Follow a wikilink
- [ ] Write a note of your own

#glass #demo
