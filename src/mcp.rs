//! Minimal stdio MCP server (newline-delimited JSON-RPC 2.0, tools only).
//! Lets agents list/read/search/write notes and query links through one process.

use std::io::{self, BufRead, Write};
use std::path::Path;

use serde_json::{json, Value};

use crate::vault::{
    backlinks, build_graph, load, load_all, normalize_rel, outgoing, save, scan, search, title_for,
    Graph,
};

pub fn serve(vault: &Path) -> io::Result<()> {
    let stdin = io::stdin();
    let stdout = io::stdout();
    let mut out = io::BufWriter::new(stdout.lock());
    for line in stdin.lock().lines() {
        let line = line?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Ok(msg) = serde_json::from_str::<Value>(line) else {
            let resp = json!({"jsonrpc":"2.0","id":Value::Null,"error":{"code":-32700,"message":"parse error"}});
            writeln!(out, "{resp}")?;
            out.flush()?;
            continue;
        };
        // Notifications (no id) never get a response.
        let Some(id) = msg.get("id").cloned() else {
            continue;
        };
        let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
        let params = msg.get("params");
        let resp = match handle(vault, method, params) {
            Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
            Err((code, message)) => {
                json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
            }
        };
        writeln!(out, "{resp}")?;
        out.flush()?;
    }
    Ok(())
}

fn handle(vault: &Path, method: &str, params: Option<&Value>) -> Result<Value, (i64, String)> {
    match method {
        "initialize" => {
            let requested = params
                .and_then(|p| p.get("protocolVersion"))
                .and_then(Value::as_str)
                .unwrap_or("2024-11-05");
            Ok(json!({
                "protocolVersion": requested,
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "glass", "version": env!("CARGO_PKG_VERSION")},
                "instructions": "Local Markdown vault. Use list_notes, read_note, search_notes, get_links, get_graph, and write_note (creates parents, overwrite or mode=append). Paths are vault-relative; .md is optional. Links use [[wikilinks]] or local Markdown links."
            }))
        }
        "ping" | "notifications/initialized" => Ok(json!({})),
        "tools/list" => Ok(json!({"tools": tools()})),
        "tools/call" => {
            let params = params.ok_or((-32602, "missing params".to_string()))?;
            let name = params
                .get("name")
                .and_then(Value::as_str)
                .ok_or((-32602, "missing tool name".to_string()))?;
            let args = params
                .get("arguments")
                .cloned()
                .unwrap_or_else(|| json!({}));
            match call_tool(vault, name, &args) {
                Ok(text) => Ok(json!({"content": [{"type": "text", "text": text}]})),
                Err(message) => {
                    Ok(json!({"content": [{"type": "text", "text": message}], "isError": true}))
                }
            }
        }
        _ => Err((-32601, format!("method not found: {method}"))),
    }
}

fn tools() -> Vec<Value> {
    let path =
        json!({"type": "string", "description": "Vault-relative note path; .md is optional"});
    vec![
        json!({
            "name": "list_notes",
            "description": "List every Markdown note in the vault, one vault-relative path per line.",
            "inputSchema": {"type": "object", "properties": {}}
        }),
        json!({
            "name": "read_note",
            "description": "Read the full Markdown content of a note.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]}
        }),
        json!({
            "name": "write_note",
            "description": "Create or update a note. Atomic write; parent folders are created. Default mode overwrites; mode='append' appends.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "path": path,
                    "content": {"type": "string", "description": "Markdown content to write"},
                    "mode": {"type": "string", "enum": ["overwrite", "append"], "description": "Write mode (default overwrite)"}
                },
                "required": ["path", "content"]
            }
        }),
        json!({
            "name": "search_notes",
            "description": "Case-insensitive substring search across note bodies and titles. Returns 'path:line: text' hits.",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "query": {"type": "string"},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 300, "description": "Max hits (default 50)"}
                },
                "required": ["query"]
            }
        }),
        json!({
            "name": "get_links",
            "description": "Get outgoing links, backlinks and unresolved links for one note as JSON.",
            "inputSchema": {"type": "object", "properties": {"path": path}, "required": ["path"]}
        }),
        json!({
            "name": "get_graph",
            "description": "Get the whole vault link graph as JSON: nodes, edges, unresolved links.",
            "inputSchema": {"type": "object", "properties": {}}
        }),
    ]
}

fn arg_str<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| format!("missing string argument: {key}"))
}

fn link_obj(graph: &Graph, path: &str) -> Value {
    json!({"path": path, "title": title_for(graph, path)})
}

fn call_tool(vault: &Path, name: &str, args: &Value) -> Result<String, String> {
    match name {
        "list_notes" => {
            let notes = scan(vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            if notes.is_empty() {
                Ok("Vault is empty.".to_string())
            } else {
                Ok(notes
                    .iter()
                    .map(|n| n.path.as_str())
                    .collect::<Vec<_>>()
                    .join("\n"))
            }
        }
        "read_note" => {
            let path = arg_str(args, "path")?;
            let rel = normalize_rel(path)?;
            load(vault, &rel).map_err(|e| format!("cannot read {rel}: {e}"))
        }
        "write_note" => {
            let path = arg_str(args, "path")?;
            let content = arg_str(args, "content")?;
            let rel = normalize_rel(path)?;
            let append = matches!(args.get("mode").and_then(Value::as_str), Some("append"));
            let body = if append {
                match load(vault, &rel) {
                    Ok(mut existing) => {
                        existing.push_str(content);
                        existing
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => content.to_string(),
                    Err(e) => return Err(format!("cannot append to {rel}: {e}")),
                }
            } else {
                content.to_string()
            };
            let saved = save(vault, &rel, &body).map_err(|e| format!("cannot write {rel}: {e}"))?;
            Ok(format!("Saved {saved} ({} bytes)", body.len()))
        }
        "search_notes" => {
            let query = arg_str(args, "query")?;
            if query.trim().is_empty() {
                return Err("query must not be empty".to_string());
            }
            let limit = args
                .get("limit")
                .and_then(Value::as_u64)
                .unwrap_or(50)
                .clamp(1, 300) as usize;
            let notes = load_all(vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            let hits = search(&notes, query);
            if hits.is_empty() {
                return Ok("No matches.".to_string());
            }
            let mut text = hits
                .iter()
                .take(limit)
                .map(|h| {
                    if h.line == 0 {
                        format!("{}: title: {}", h.path, h.text)
                    } else {
                        format!("{}:{}: {}", h.path, h.line, h.text)
                    }
                })
                .collect::<Vec<_>>()
                .join("\n");
            if hits.len() > limit {
                text.push_str(&format!("\n... {} more hits", hits.len() - limit));
            }
            Ok(text)
        }
        "get_links" => {
            let path = arg_str(args, "path")?;
            let rel = normalize_rel(path)?;
            let notes = load_all(vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            let graph = build_graph(&notes);
            if !graph.nodes.iter().any(|n| n.path == rel) {
                return Err(format!("note not found: {rel}"));
            }
            let out: Vec<Value> = outgoing(&graph, &rel)
                .into_iter()
                .map(|p| link_obj(&graph, p))
                .collect();
            let back: Vec<Value> = backlinks(&graph, &rel)
                .into_iter()
                .map(|p| link_obj(&graph, p))
                .collect();
            let unresolved: Vec<&str> = graph
                .unresolved
                .iter()
                .filter(|(from, _)| from == &rel)
                .map(|(_, target)| target.as_str())
                .collect();
            let value =
                json!({"note": rel, "outgoing": out, "backlinks": back, "unresolved": unresolved});
            Ok(value.to_string())
        }
        "get_graph" => {
            let notes = load_all(vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            let graph = build_graph(&notes);
            let nodes: Vec<Value> = graph
                .nodes
                .iter()
                .map(|n| json!({"path": n.path, "title": n.title, "degree": n.degree}))
                .collect();
            let edges: Vec<Value> = graph
                .edges
                .iter()
                .map(|e| json!({"from": e.from, "to": e.to}))
                .collect();
            let unresolved: Vec<Value> = graph
                .unresolved
                .iter()
                .map(|(from, target)| json!({"from": from, "target": target}))
                .collect();
            Ok(json!({"nodes": nodes, "edges": edges, "unresolved": unresolved}).to_string())
        }
        _ => Err(format!("unknown tool: {name}")),
    }
}
