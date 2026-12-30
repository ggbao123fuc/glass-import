use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use glass::app::GlassApp;
use glass::mcp;
use glass::vault::{
    backlinks, build_graph, load, load_all, normalize_rel, outgoing, save, scan, search, title_for,
    unique_note_path,
};
use serde_json::json;

fn main() {
    if let Err(e) = run() {
        eprintln!("glass: {e}");
        std::process::exit(1);
    }
}

fn run() -> Result<(), String> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let (mut vault, mut json, cmd_idx) = parse_leading(&raw)?;
    if cmd_idx >= raw.len() {
        return run_gui(vault, None);
    }
    let cmd = raw[cmd_idx].as_str();
    let rest = &raw[cmd_idx + 1..];

    match cmd {
        "gui" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            if !pos.is_empty() {
                return Err("usage: glass [--vault DIR] gui".into());
            }
            run_gui(vault, None)
        }
        "open" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            let note = pos
                .first()
                .ok_or("usage: glass [--vault DIR] open <note>")?;
            let rel = note_for_gui(&vault, note)?;
            if !vault.join(&rel).exists() {
                return Err(format!("note not found: {rel}"));
            }
            run_gui(vault, Some(rel))
        }
        "list" | "ls" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            if !pos.is_empty() {
                return Err("usage: glass [--vault DIR] list [--json]".into());
            }
            let notes =
                scan(&vault).map_err(|e| format!("cannot scan vault {}: {e}", vault.display()))?;
            if json {
                let arr: Vec<_> = notes
                    .iter()
                    .map(|n| json!({"path": n.path, "title": n.title}))
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(&arr).map_err(|e| e.to_string())?
                );
            } else {
                for n in &notes {
                    println!("{}", n.path);
                }
            }
            Ok(())
        }
        "read" | "cat" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            let note = pos
                .first()
                .ok_or("usage: glass [--vault DIR] read <note> [--json]")?;
            let rel = normalize_rel(note)?;
            let content = load(&vault, &rel).map_err(|e| format!("cannot read {rel}: {e}"))?;
            if json {
                println!(
                    "{}",
                    json!({"path": rel, "title": title_of(&rel), "content": content})
                );
            } else {
                print!("{content}");
            }
            Ok(())
        }
        "write" => {
            let w = parse_write(rest, &mut vault, &mut json)?;
            let note = w
                .pos
                .first()
                .ok_or("usage: glass [--vault DIR] write <note> --content TEXT [--append]")?;
            let rel = normalize_rel(note)?;
            let incoming = match w.content {
                Some(c) => c,
                None => read_stdin()?,
            };
            let body = if w.append {
                match load(&vault, &rel) {
                    Ok(mut existing) => {
                        existing.push_str(&incoming);
                        existing
                    }
                    Err(e) if e.kind() == io::ErrorKind::NotFound => incoming,
                    Err(e) => return Err(format!("cannot append to {rel}: {e}")),
                }
            } else {
                incoming
            };
            let saved =
                save(&vault, &rel, &body).map_err(|e| format!("cannot write {rel}: {e}"))?;
            if json {
                println!("{}", json!({"path": saved, "bytes": body.len()}));
            } else {
                println!("{saved}");
            }
            Ok(())
        }
        "new" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            let title = if pos.is_empty() {
                "Untitled".to_string()
            } else {
                pos.join(" ")
            };
            let rel = unique_note_path(&vault, &title);
            let heading = title.trim().trim_end_matches(".md");
            let body = format!(
                "# {}\n\n",
                if heading.is_empty() {
                    "Untitled"
                } else {
                    heading
                }
            );
            let saved =
                save(&vault, &rel, &body).map_err(|e| format!("cannot create {rel}: {e}"))?;
            if json {
                println!("{}", json!({"path": saved, "title": title_of(&saved)}));
            } else {
                println!("{saved}");
            }
            Ok(())
        }
        "search" | "grep" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            let query = pos.join(" ");
            if query.trim().is_empty() {
                return Err("usage: glass [--vault DIR] search <query> [--json]".into());
            }
            let notes = load_all(&vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            let hits = search(&notes, &query);
            if json {
                let arr: Vec<_> = hits
                    .iter()
                    .map(|h| json!({"path": h.path, "line": h.line, "text": h.text}))
                    .collect();
                println!(
                    "{}",
                    serde_json::to_string(&arr).map_err(|e| e.to_string())?
                );
            } else if hits.is_empty() {
                println!("No matches.");
            } else {
                for h in &hits {
                    if h.line == 0 {
                        println!("{}: title: {}", h.path, h.text);
                    } else {
                        println!("{}:{}: {}", h.path, h.line, h.text);
                    }
                }
            }
            Ok(())
        }
        "graph" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            if !pos.is_empty() {
                return Err("usage: glass [--vault DIR] graph [--json]".into());
            }
            let notes = load_all(&vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            let g = build_graph(&notes);
            if json {
                let nodes: Vec<_> = g
                    .nodes
                    .iter()
                    .map(|n| json!({"path": n.path, "title": n.title, "degree": n.degree}))
                    .collect();
                let edges: Vec<_> = g
                    .edges
                    .iter()
                    .map(|e| json!({"from": e.from, "to": e.to}))
                    .collect();
                let unresolved: Vec<_> = g
                    .unresolved
                    .iter()
                    .map(|(from, target)| json!({"from": from, "target": target}))
                    .collect();
                println!(
                    "{}",
                    json!({"nodes": nodes, "edges": edges, "unresolved": unresolved})
                );
            } else {
                println!(
                    "{} notes, {} links, {} unresolved",
                    g.nodes.len(),
                    g.edges.len(),
                    g.unresolved.len()
                );
                for e in &g.edges {
                    println!("{} -> {}", e.from, e.to);
                }
                for (from, target) in &g.unresolved {
                    println!("? {from} -> {target}");
                }
            }
            Ok(())
        }
        "links" | "backlinks" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            let note = pos
                .first()
                .ok_or_else(|| format!("usage: glass [--vault DIR] {cmd} <note> [--json]"))?;
            let rel = normalize_rel(note)?;
            let notes = load_all(&vault).map_err(|e| format!("cannot scan vault: {e}"))?;
            let g = build_graph(&notes);
            let out: Vec<&str> = if cmd == "links" {
                outgoing(&g, &rel)
            } else {
                Vec::new()
            };
            let back: Vec<&str> = if cmd == "links" {
                backlinks(&g, &rel)
            } else {
                backlinks(&g, &rel)
            };
            let exists = g.nodes.iter().any(|n| n.path == rel);
            if !exists && out.is_empty() && back.is_empty() {
                return Err(format!("note not found in graph: {rel}"));
            }
            if json {
                let obj = if cmd == "links" {
                    let unres: Vec<&str> = g
                        .unresolved
                        .iter()
                        .filter(|(f, _)| f == &rel)
                        .map(|(_, t)| t.as_str())
                        .collect();
                    json!({
                        "note": rel,
                        "outgoing": out.iter().map(|p| json!({"path": p, "title": title_for(&g, p)})).collect::<Vec<_>>(),
                        "backlinks": back.iter().map(|p| json!({"path": p, "title": title_for(&g, p)})).collect::<Vec<_>>(),
                        "unresolved": unres
                    })
                } else {
                    json!({
                        "note": rel,
                        "backlinks": back.iter().map(|p| json!({"path": p, "title": title_for(&g, p)})).collect::<Vec<_>>()
                    })
                };
                println!("{}", obj);
            } else if cmd == "links" {
                println!("outgoing:");
                for p in &out {
                    println!("  {} -> {}", title_for(&g, p), p);
                }
                let unres: Vec<&str> = g
                    .unresolved
                    .iter()
                    .filter(|(f, _)| f == &rel)
                    .map(|(_, t)| t.as_str())
                    .collect();
                for t in unres {
                    println!("  ? -> {t}");
                }
                println!("backlinks:");
                for p in &back {
                    println!("  {} <- {}", title_for(&g, p), p);
                }
            } else if back.is_empty() {
                println!("No backlinks.");
            } else {
                for p in &back {
                    println!("{p}");
                }
            }
            Ok(())
        }
        "mcp" => {
            let pos = parse_common(rest, &mut vault, &mut json)?;
            if !pos.is_empty() {
                return Err("usage: glass [--vault DIR] mcp".into());
            }
            let v = fs::canonicalize(&vault).unwrap_or(vault);
            mcp::serve(&v).map_err(|e| format!("mcp server error: {e}"))
        }
        "help" => {
            print_help();
            Ok(())
        }
        "version" => {
            println!("glass {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        other => {
            if rest.is_empty() {
                let p = PathBuf::from(other);
                if p.is_dir() {
                    return run_gui(p, None);
                }
                if p.is_file() && p.extension().is_some_and(|e| e.eq_ignore_ascii_case("md")) {
                    let abs = fs::canonicalize(&p)
                        .map_err(|e| format!("cannot open {}: {e}", p.display()))?;
                    let parent = abs.parent().unwrap_or(Path::new(".")).to_path_buf();
                    let name = abs
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    return run_gui(parent, Some(name));
                }
            }
            Err(format!(
                "unknown command: {other}\nRun 'glass --help' for usage."
            ))
        }
    }
}

fn title_of(path: &str) -> String {
    glass::vault::title_of(path)
}

struct WriteArgs {
    pos: Vec<String>,
    content: Option<String>,
    append: bool,
}

fn parse_leading(raw: &[String]) -> Result<(PathBuf, bool, usize), String> {
    let mut vault = PathBuf::from(".");
    let mut json = false;
    let mut i = 0;
    while i < raw.len() {
        match raw[i].as_str() {
            "--vault" | "-v" => {
                vault = PathBuf::from(raw.get(i + 1).ok_or("--vault requires a directory")?);
                i += 2;
            }
            "--json" => {
                json = true;
                i += 1;
            }
            "--help" | "-h" => {
                print_help();
                std::process::exit(0);
            }
            "--version" | "-V" => {
                println!("glass {}", env!("CARGO_PKG_VERSION"));
                std::process::exit(0);
            }
            s if s.starts_with("--vault=") => {
                vault = PathBuf::from(&s["--vault=".len()..]);
                i += 1;
            }
            _ => break,
        }
    }
    Ok((vault, json, i))
}

fn parse_common(
    args: &[String],
    vault: &mut PathBuf,
    json: &mut bool,
) -> Result<Vec<String>, String> {
    let mut pos = Vec::new();
    let mut literal = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if literal {
            pos.push(args[i].clone());
            i += 1;
            continue;
        }
        match a {
            "--" => {
                literal = true;
                i += 1;
            }
            "--vault" | "-v" => {
                *vault = PathBuf::from(args.get(i + 1).ok_or("--vault requires a directory")?);
                i += 2;
            }
            "--json" => {
                *json = true;
                i += 1;
            }
            s if s.starts_with("--vault=") => {
                *vault = PathBuf::from(&s["--vault=".len()..]);
                i += 1;
            }
            s if s.starts_with('-') && s != "-" => return Err(format!("unknown option: {s}")),
            _ => {
                pos.push(args[i].clone());
                i += 1;
            }
        }
    }
    Ok(pos)
}

fn parse_write(args: &[String], vault: &mut PathBuf, json: &mut bool) -> Result<WriteArgs, String> {
    let mut pos = Vec::new();
    let mut content = None;
    let mut append = false;
    let mut literal = false;
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if literal {
            pos.push(args[i].clone());
            i += 1;
            continue;
        }
        match a {
            "--" => {
                literal = true;
                i += 1;
            }
            "--vault" | "-v" => {
                *vault = PathBuf::from(args.get(i + 1).ok_or("--vault requires a directory")?);
                i += 2;
            }
            "--json" => {
                *json = true;
                i += 1;
            }
            "--append" | "-a" => {
                append = true;
                i += 1;
            }
            "--content" | "-c" => {
                content = Some(
                    args.get(i + 1)
                        .ok_or("--content requires a value")
                        .cloned()?,
                );
                i += 2;
            }
            s if s.starts_with("--content=") => {
                content = Some(s["--content=".len()..].to_string());
                i += 1;
            }
            s if s.starts_with("--vault=") => {
                *vault = PathBuf::from(&s["--vault=".len()..]);
                i += 1;
            }
            s if s.starts_with('-') && s != "-" => return Err(format!("unknown option: {s}")),
            _ => {
                pos.push(args[i].clone());
                i += 1;
            }
        }
    }
    Ok(WriteArgs {
        pos,
        content,
        append,
    })
}

fn read_stdin() -> Result<String, String> {
    let mut s = String::new();
    io::stdin()
        .read_to_string(&mut s)
        .map_err(|e| format!("cannot read stdin: {e}"))?;
    Ok(s)
}

fn note_for_gui(vault: &Path, note: &str) -> Result<String, String> {
    let p = Path::new(note);
    if p.is_absolute() {
        let root = fs::canonicalize(vault).unwrap_or_else(|_| vault.to_path_buf());
        let abs = fs::canonicalize(p).map_err(|e| format!("cannot open {}: {e}", p.display()))?;
        let rel = abs
            .strip_prefix(&root)
            .map_err(|_| format!("note is outside vault {}", root.display()))?;
        Ok(rel.to_string_lossy().replace('\\', "/"))
    } else {
        normalize_rel(note)
    }
}

fn run_gui(vault: PathBuf, open: Option<String>) -> Result<(), String> {
    use eframe::egui;
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Glass")
            .with_app_id("glass")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([680.0, 440.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Glass",
        options,
        Box::new(move |cc| Ok(Box::new(GlassApp::new(cc, vault.clone(), open.clone())))),
    )
    .map_err(|e| format!("GUI error: {e}"))
}

fn print_help() {
    println!(
        "\
glass {ver} — fast, content-first Markdown vault (GUI + CLI + MCP)

USAGE
  glass [--vault DIR]                          Launch the GUI (default vault: .)
  glass [--vault DIR] open <note>              Launch the GUI focused on a note
  glass --vault DIR list [--json]              List notes (vault-relative paths)
  glass --vault DIR read <note> [--json]       Print a note
  glass --vault DIR write <note> --content TEXT [--append]
  glass --vault DIR write <note> < file.md [--append]
  glass --vault DIR new [title]                Create a note, print its path
  glass --vault DIR search <query> [--json]    Search bodies + titles
  glass --vault DIR graph [--json]             Nodes, edges, unresolved links
  glass --vault DIR links <note> [--json]      Outgoing + backlinks + unresolved
  glass --vault DIR backlinks <note> [--json]
  glass --vault DIR mcp                        Stdio MCP server for AI agents

FLAGS
  --vault, -v DIR   Vault folder (default: current directory; created by GUI)
  --json            Machine-readable output (compact JSON)
  --help, -h        This help
  --version, -V     Version

GUI KEYS
  Ctrl+S save        Ctrl+E edit/read     Ctrl+B file list    Ctrl+G graph
  Ctrl+P filter      Ctrl+N new note      Ctrl+W close tab    Ctrl+\\ split panes
  Shift+click a file to open it in the other pane.
  Links: [[Note]], [[Note|alias]], [[Folder/Note]] and [text](Note.md).
  Edits auto-save after a short pause; disk changes from agents reload automatically.
",
        ver = env!("CARGO_PKG_VERSION")
    );
}
