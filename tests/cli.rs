use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use serde_json::{json, Value};

fn bin() -> &'static str {
    env!("CARGO_BIN_EXE_glass")
}

fn vault(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("glass-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn run(vault: &PathBuf, args: &[&str]) -> std::process::Output {
    Command::new(bin())
        .arg("--vault")
        .arg(vault)
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn cli_roundtrip() {
    let v = vault("cli");
    let out = run(&v, &["new", "Alpha"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "Alpha.md");

    // Content that looks like a flag must still be written literally.
    let out = run(
        &v,
        &[
            "write",
            "Notes/Beta",
            "--content",
            "--json is literal\n[[Alpha]]\n",
        ],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );

    let out = run(
        &v,
        &["write", "Notes/Beta", "--append", "--content", "more\n"],
    );
    assert!(out.status.success());

    let out = run(&v, &["list", "--json"]);
    assert!(out.status.success());
    let list: Value = serde_json::from_slice(&out.stdout).unwrap();
    let paths: Vec<&str> = list
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["path"].as_str().unwrap())
        .collect();
    assert_eq!(paths, vec!["Alpha.md", "Notes/Beta.md"]);

    let out = run(&v, &["read", "Notes/Beta", "--json"]);
    let read: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(read["content"]
        .as_str()
        .unwrap()
        .starts_with("--json is literal"));

    let out = run(&v, &["search", "literal", "--json"]);
    let hits: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(hits[0]["path"], "Notes/Beta.md");
    assert_eq!(hits[0]["line"], 1);

    let out = run(&v, &["graph", "--json"]);
    let graph: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(graph["edges"][0]["from"], "Notes/Beta.md");
    assert_eq!(graph["edges"][0]["to"], "Alpha.md");

    let out = run(&v, &["links", "Alpha", "--json"]);
    let links: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(links["backlinks"][0]["path"], "Notes/Beta.md");

    // Traversal must be rejected and must not touch a sibling file.
    let out = run(&v, &["write", "../escape", "--content", "nope"]);
    assert!(!out.status.success());
    assert!(!v.parent().unwrap().join("escape.md").exists());

    let _ = fs::remove_dir_all(&v);
}

#[test]
fn mcp_stdio_roundtrip() {
    let v = vault("mcp");
    let mut child = Command::new(bin())
        .arg("--vault")
        .arg(&v)
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let requests = [
        json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"test","version":"1"}}}),
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        json!({"jsonrpc":"2.0","id":2,"method":"tools/list"}),
        json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"write_note","arguments":{"path":"Inbox/From Agent","content":"# Agent\nlinks [[Index]]\n"}}}),
        json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"write_note","arguments":{"path":"Index","content":"# Index\n"}}}),
        json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"read_note","arguments":{"path":"Inbox/From Agent"}}}),
        json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"get_links","arguments":{"path":"Index.md"}}}),
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"write_note","arguments":{"path":"../escape","content":"nope"}}}),
        json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"get_graph","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":9,"method":"search_notes","params":{}}),
    ];
    {
        let stdin = child.stdin.as_mut().unwrap();
        for r in &requests {
            writeln!(stdin, "{r}").unwrap();
        }
    }
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let stdout = String::from_utf8(out.stdout).unwrap();
    let responses: Vec<Value> = stdout
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    // 10 requests, one is a notification -> 9 responses.
    assert_eq!(responses.len(), 9, "{stdout}");
    let by_id = |id: i64| responses.iter().find(|r| r["id"] == id).unwrap().clone();

    assert_eq!(by_id(1)["result"]["protocolVersion"], "2024-11-05");
    let list_resp = by_id(2);
    let tools = list_resp["result"]["tools"].as_array().unwrap();
    let names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(
        names,
        vec![
            "list_notes",
            "read_note",
            "write_note",
            "search_notes",
            "get_links",
            "get_graph"
        ]
    );
    assert!(by_id(3)["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("Saved Inbox/From Agent.md"));
    assert!(by_id(5)["result"]["content"][0]["text"]
        .as_str()
        .unwrap()
        .contains("[[Index]]"));
    let links: Value =
        serde_json::from_str(by_id(6)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(links["backlinks"][0]["path"], "Inbox/From Agent.md");
    assert_eq!(by_id(7)["result"]["isError"], true);
    let graph: Value =
        serde_json::from_str(by_id(8)["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(graph["edges"].as_array().unwrap().len(), 1);
    assert!(by_id(9)["error"]["code"].is_number());
    assert!(!v.parent().unwrap().join("escape.md").exists());
    assert!(v.join("Inbox/From Agent.md").exists());

    let _ = fs::remove_dir_all(&v);
}
