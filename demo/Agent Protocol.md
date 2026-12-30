# Agent Protocol

Agents never need to drive the GUI. Two doors use the same vault core:

## 1. CLI

```bash
glass --vault . list --json
glass --vault . read Index --json
glass --vault . search "atomic"
glass --vault . links Graph --json
printf 'agent note' | glass --vault . write Agent/Tasks --append
```

## 2. MCP over stdio

Start `glass --vault . mcp` and connect any MCP client. Available tools:

- `list_notes`
- `read_note`
- `write_note` (overwrite or append, creates parent folders)
- `search_notes`
- `get_links`
- `get_graph`

The GUI notices external edits within about two seconds and reloads clean buffers. If you have unsaved local edits, Glass keeps them and auto-saves them, so an agent writing at the same moment can be overwritten.

See [[Architecture]] and [[Index]].
