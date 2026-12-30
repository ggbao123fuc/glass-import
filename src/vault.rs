//! Vault index, links, graph and search. No GUI dependencies.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug)]
pub struct NoteMeta {
    pub path: String,
    pub title: String,
    pub modified: Option<SystemTime>,
}

#[derive(Clone, Debug)]
pub struct Note {
    pub path: String,
    pub title: String,
    pub content: String,
}

#[derive(Clone, Debug)]
pub struct GraphNode {
    pub path: String,
    pub title: String,
    pub degree: usize,
}

#[derive(Clone, Debug)]
pub struct Edge {
    pub from: String,
    pub to: String,
}

#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub nodes: Vec<GraphNode>,
    pub edges: Vec<Edge>,
    pub unresolved: Vec<(String, String)>,
}

#[derive(Clone, Debug)]
pub struct Hit {
    pub path: String,
    pub line: usize,
    pub text: String,
}

pub fn title_of(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or(path)
        .to_string()
}

const SKIP_DIRS: &[&str] = &["node_modules", "target", ".git", ".obsidian", ".trash"];

/// Recursively index Markdown files. Hidden files and build/VCS folders are ignored.
pub fn scan(vault: &Path) -> io::Result<Vec<NoteMeta>> {
    let mut stack = vec![vault.to_path_buf()];
    let mut out = Vec::new();
    while let Some(dir) = stack.pop() {
        let entries = match fs::read_dir(&dir) {
            Ok(e) => e,
            Err(e) if dir == vault => return Err(e),
            Err(_) => continue,
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let name = name.to_string_lossy();
            if name.starts_with('.') || SKIP_DIRS.contains(&name.as_ref()) {
                continue;
            }
            let path = entry.path();
            let Ok(meta) = entry.metadata() else { continue };
            if meta.is_dir() {
                stack.push(path);
            } else if meta.is_file()
                && path
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("md"))
            {
                let Ok(rel) = path.strip_prefix(vault) else {
                    continue;
                };
                let rel = rel
                    .components()
                    .filter_map(|c| match c {
                        Component::Normal(s) => Some(s.to_string_lossy().into_owned()),
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("/");
                out.push(NoteMeta {
                    title: title_of(&rel),
                    path: rel,
                    modified: meta.modified().ok(),
                });
            }
        }
    }
    out.sort_by(|a, b| {
        a.title
            .to_lowercase()
            .cmp(&b.title.to_lowercase())
            .then_with(|| a.path.cmp(&b.path))
    });
    Ok(out)
}

/// Normalize a user/agent supplied vault-relative note path. Adds `.md` if missing.
pub fn normalize_rel(input: &str) -> Result<String, String> {
    let raw = input.trim().replace('\\', "/");
    let raw = raw.trim_start_matches("./").trim_start_matches('/');
    if raw.is_empty() {
        return Err("empty note path".into());
    }
    let mut parts = Vec::new();
    for comp in Path::new(raw).components() {
        match comp {
            Component::Normal(s) => {
                let s = s.to_string_lossy();
                if s.starts_with('.') {
                    return Err("hidden path segments are not allowed".into());
                }
                parts.push(s.into_owned());
            }
            _ => return Err("path must stay inside the vault".into()),
        }
    }
    let mut rel = parts.join("/");
    if !rel.to_lowercase().ends_with(".md") {
        rel.push_str(".md");
    }
    Ok(rel)
}

pub fn note_path(vault: &Path, rel: &str) -> Result<(String, PathBuf), String> {
    let rel = normalize_rel(rel)?;
    let path = vault.join(&rel);
    Ok((rel, path))
}

pub fn load(vault: &Path, rel: &str) -> io::Result<String> {
    let (_, path) = note_path(vault, rel).map_err(io::Error::other)?;
    fs::read_to_string(path)
}

/// Atomic save: write a sibling temp file, then rename over the target.
pub fn save(vault: &Path, rel: &str, content: &str) -> io::Result<String> {
    let (rel, path) = note_path(vault, rel).map_err(io::Error::other)?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(".glass-tmp-{}-{stamp}", std::process::id()));
    fs::write(&tmp, content)?;
    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(rel)
}

/// Pick a free note path for a title inside the vault root.
pub fn unique_note_path(vault: &Path, title: &str) -> String {
    let cleaned: String = title
        .trim()
        .trim_end_matches(".md")
        .chars()
        .map(|c| {
            if "/\\:*?\"<>|#[]^".contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches('-');
    let base = if cleaned.is_empty() {
        "Untitled"
    } else {
        cleaned
    };
    for n in 1..10_000 {
        let name = if n == 1 {
            base.to_string()
        } else {
            format!("{base}-{n}")
        };
        let rel = format!("{name}.md");
        if !vault.join(&rel).exists() {
            return rel;
        }
    }
    format!("{base}-{}.md", std::process::id())
}

pub fn load_all(vault: &Path) -> io::Result<Vec<Note>> {
    let metas = scan(vault)?;
    Ok(metas
        .into_iter()
        .filter_map(|m| {
            let content = load(vault, &m.path).ok()?;
            Some(Note {
                path: m.path,
                title: m.title,
                content,
            })
        })
        .collect())
}

fn clip(s: &str, max_chars: usize) -> String {
    let s = s.trim();
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push('…');
    out
}

pub fn search(notes: &[Note], query: &str) -> Vec<Hit> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    'notes: for note in notes {
        let mut found = false;
        for (i, line) in note.content.lines().enumerate() {
            if line.to_lowercase().contains(&q) {
                hits.push(Hit {
                    path: note.path.clone(),
                    line: i + 1,
                    text: clip(line, 160),
                });
                found = true;
                if hits.len() >= 300 {
                    break 'notes;
                }
            }
        }
        if !found && note.title.to_lowercase().contains(&q) {
            hits.push(Hit {
                path: note.path.clone(),
                line: 0,
                text: note.title.clone(),
            });
        }
    }
    hits
}

/// Replace inline code spans with spaces so md/wikilinks inside backticks are ignored.
fn mask_code(line: &str) -> Vec<char> {
    let chars: Vec<char> = line.chars().collect();
    let mut out = chars.clone();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '`' {
            let mut run = 1;
            while i + run < chars.len() && chars[i + run] == '`' {
                run += 1;
            }
            let mut j = i + run;
            let mut close = None;
            while j < chars.len() {
                if chars[j] == '`' {
                    let mut r = 1;
                    while j + r < chars.len() && chars[j + r] == '`' {
                        r += 1;
                    }
                    if r == run {
                        close = Some(j + run);
                        break;
                    }
                    j += r;
                } else {
                    j += 1;
                }
            }
            if let Some(end) = close {
                for c in out.iter_mut().take(end).skip(i) {
                    *c = ' ';
                }
                i = end;
                continue;
            }
            i += run;
        } else {
            i += 1;
        }
    }
    out
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = |b: u8| (b as char).to_digit(16);
            if let (Some(h), Some(l)) = (hex(bytes[i + 1]), hex(bytes[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Extract raw link targets from Markdown: `[[wikilinks]]` and local `[text](note.md)` links.
/// Links inside fenced/inline code are ignored.
pub fn extract_links(content: &str) -> Vec<String> {
    let mut targets = Vec::new();
    let mut fence: Option<char> = None;
    for line in content.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next();
        if let Some(c) = marker.filter(|c| *c == '`' || *c == '~') {
            let run = trimmed.chars().take_while(|x| *x == c).count();
            if run >= 3 {
                match fence {
                    None => {
                        fence = Some(c);
                        continue;
                    }
                    Some(f) if f == c => {
                        fence = None;
                        continue;
                    }
                    _ => {}
                }
            }
        }
        if fence.is_some() {
            continue;
        }
        let masked = mask_code(line);
        let s: String = masked.iter().collect();
        let bytes = s.as_bytes();
        let mut i = 0;
        while i + 1 < bytes.len() {
            if bytes[i] == b'[' && bytes[i + 1] == b'[' {
                if let Some(rel) = s[i + 2..].find("]]") {
                    let inner = &s[i + 2..i + 2 + rel];
                    let target = inner
                        .split('|')
                        .next()
                        .unwrap_or("")
                        .split('#')
                        .next()
                        .unwrap_or("")
                        .trim();
                    if !target.is_empty() {
                        targets.push(target.to_string());
                    }
                    i += 2 + rel + 2;
                    continue;
                }
            }
            if bytes[i] == b']' && bytes[i + 1] == b'(' {
                let mut open = i;
                while open > 0 && bytes[open - 1] != b'[' && bytes[open - 1] != b'\n' {
                    open -= 1;
                }
                let image = open >= 2 && bytes[open - 1] == b'[' && bytes[open - 2] == b'!';
                if let Some(rel) = s[i + 2..].find(')') {
                    let raw = s[i + 2..i + 2 + rel].trim();
                    let raw = raw
                        .strip_prefix('<')
                        .and_then(|r| r.split('>').next())
                        .unwrap_or(raw);
                    let dest = raw.split_whitespace().next().unwrap_or("");
                    let lower = dest.to_lowercase();
                    let is_url = lower.starts_with("http://")
                        || lower.starts_with("https://")
                        || lower.starts_with("mailto:")
                        || lower.starts_with("glass:")
                        || lower.starts_with('#')
                        || dest.is_empty();
                    let ext_ok = match Path::new(dest).extension().and_then(|e| e.to_str()) {
                        None => true,
                        Some(e) => e.eq_ignore_ascii_case("md"),
                    };
                    if !image && !is_url && ext_ok {
                        let dest = dest
                            .split('#')
                            .next()
                            .unwrap_or("")
                            .split('?')
                            .next()
                            .unwrap_or("");
                        let dest = percent_decode(dest);
                        let dest = dest.trim().trim_start_matches("./");
                        if !dest.is_empty() {
                            targets.push(dest.to_string());
                        }
                    }
                    i += 2 + rel + 1;
                    continue;
                }
            }
            i += 1;
        }
    }
    targets
}

fn key_no_ext(path: &str) -> String {
    let bytes = path.as_bytes();
    let p = if bytes.len() >= 3 && bytes[bytes.len() - 3..].eq_ignore_ascii_case(b".md") {
        &path[..path.len() - 3]
    } else {
        path
    };
    p.to_lowercase()
}

/// Resolve a link target (wikilink or Markdown link) against the current graph.
/// Returns the note path, or `None` when the target is not in the vault.
pub fn resolve_target<'a>(graph: &'a Graph, source: &str, target: &str) -> Option<&'a str> {
    let target = target.trim();
    let target = target.split('#').next().unwrap_or("").trim();
    let target = target.trim_start_matches("./").trim_start_matches('/');
    let t_key = key_no_ext(target);
    if t_key.is_empty() {
        return None;
    }
    if let Some((dir, _)) = source.rsplit_once('/') {
        let rel = format!("{}/{}", dir.to_lowercase(), t_key);
        if let Some(n) = graph.nodes.iter().find(|n| key_no_ext(&n.path) == rel) {
            return Some(&n.path);
        }
    }
    if let Some(n) = graph.nodes.iter().find(|n| key_no_ext(&n.path) == t_key) {
        return Some(&n.path);
    }
    if !t_key.contains('/') {
        if let Some(n) = graph.nodes.iter().find(|n| n.title.to_lowercase() == t_key) {
            return Some(&n.path);
        }
    }
    None
}

/// Build the link graph. `notes` must contain the current content of every note.
pub fn build_graph(notes: &[Note]) -> Graph {
    let n = notes.len();
    let mut full: HashMap<String, usize> = HashMap::new();
    let mut stem: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, note) in notes.iter().enumerate() {
        full.insert(key_no_ext(&note.path), i);
        stem.entry(title_of(&note.path).to_lowercase())
            .or_default()
            .push(i);
    }

    let resolve = |source: &str, target: &str| -> Option<usize> {
        let t = target.trim().replace('\\', "/");
        let t = t.trim_start_matches("./").trim_start_matches('/');
        let t_key = key_no_ext(t);
        if t_key.is_empty() {
            return None;
        }
        let src_dir = source.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        if !src_dir.is_empty() {
            if let Some(&i) = full.get(&format!("{}/{}", src_dir.to_lowercase(), t_key)) {
                return Some(i);
            }
        }
        if let Some(&i) = full.get(&t_key) {
            return Some(i);
        }
        if !t_key.contains('/') {
            if let Some(list) = stem.get(&t_key) {
                if let Some(&i) = list.iter().find(|&&i| notes[i].path == source) {
                    return Some(i);
                }
                return list.first().copied();
            }
        }
        None
    };

    let mut edge_set: HashSet<(usize, usize)> = HashSet::new();
    let mut unresolved: Vec<(String, String)> = Vec::new();
    let mut unresolved_seen: HashSet<(String, String)> = HashSet::new();
    for (i, note) in notes.iter().enumerate() {
        for target in extract_links(&note.content) {
            match resolve(&note.path, &target) {
                Some(j) if j != i => {
                    edge_set.insert((i, j));
                }
                Some(_) => {}
                None => {
                    let pair = (note.path.clone(), target.clone());
                    if unresolved_seen.insert(pair.clone()) {
                        unresolved.push(pair);
                    }
                }
            }
        }
    }
    let mut edges_idx: Vec<(usize, usize)> = edge_set.into_iter().collect();
    edges_idx.sort_unstable();
    let mut degree = vec![0usize; n];
    let mut edges = Vec::with_capacity(edges_idx.len());
    for (a, b) in edges_idx {
        degree[a] += 1;
        degree[b] += 1;
        edges.push(Edge {
            from: notes[a].path.clone(),
            to: notes[b].path.clone(),
        });
    }
    let nodes = notes
        .iter()
        .enumerate()
        .map(|(i, note)| GraphNode {
            path: note.path.clone(),
            title: note.title.clone(),
            degree: degree[i],
        })
        .collect();
    Graph {
        nodes,
        edges,
        unresolved,
    }
}

pub fn outgoing<'a>(graph: &'a Graph, path: &str) -> Vec<&'a str> {
    graph
        .edges
        .iter()
        .filter(|e| e.from == path)
        .map(|e| e.to.as_str())
        .collect()
}

pub fn backlinks<'a>(graph: &'a Graph, path: &str) -> Vec<&'a str> {
    graph
        .edges
        .iter()
        .filter(|e| e.to == path)
        .map(|e| e.from.as_str())
        .collect()
}

pub fn title_for(graph: &Graph, path: &str) -> String {
    graph
        .nodes
        .iter()
        .find(|n| n.path == path)
        .map(|n| n.title.clone())
        .unwrap_or_else(|| path.to_string())
}

/// Fuzzy subsequence score used by quick-open. Higher is better; `None` means no match.
pub fn fuzzy_score(query: &str, title: &str) -> Option<i32> {
    let q: Vec<char> = query
        .to_lowercase()
        .chars()
        .filter(|c| !c.is_whitespace())
        .collect();
    if q.is_empty() {
        return Some(0);
    }
    let t: Vec<char> = title.to_lowercase().chars().collect();
    let mut qi = 0;
    let mut score = 0i32;
    let mut last: Option<usize> = None;
    for (i, c) in t.iter().enumerate() {
        if qi < q.len() && *c == q[qi] {
            score += 10;
            if let Some(l) = last {
                if i == l + 1 {
                    score += 15;
                } else {
                    score -= (i - l - 1).min(10) as i32;
                }
            } else {
                score -= i.min(20) as i32;
            }
            if i == 0 {
                score += 10;
            }
            last = Some(i);
            qi += 1;
        }
    }
    (qi == q.len()).then_some(score)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("glass-test-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn path_safety() {
        assert_eq!(normalize_rel("Notes/Hello").unwrap(), "Notes/Hello.md");
        assert_eq!(normalize_rel("./a.md").unwrap(), "a.md");
        assert!(normalize_rel("../secret.md").is_err());
        assert!(normalize_rel("/etc/passwd").is_ok()); // leading slash is treated as vault-relative
        assert_eq!(normalize_rel("/etc/passwd").unwrap(), "etc/passwd.md");
        assert!(normalize_rel(".git/config").is_err());
        assert!(normalize_rel("a/../../b").is_err());
        assert!(normalize_rel("").is_err());
    }

    #[test]
    fn scan_save_load_atomic() {
        let v = tmp("io");
        fs::create_dir_all(v.join("sub")).unwrap();
        fs::write(v.join("sub/a.md"), "# A").unwrap();
        fs::write(v.join("b.txt"), "no").unwrap();
        fs::write(v.join(".hidden.md"), "no").unwrap();
        let notes = scan(&v).unwrap();
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].path, "sub/a.md");
        save(&v, "sub/new note", "hello").unwrap();
        assert_eq!(load(&v, "sub/new note.md").unwrap(), "hello");
        save(&v, "sub/new note.md", "updated").unwrap();
        assert_eq!(load(&v, "sub/new note.md").unwrap(), "updated");
        assert_eq!(unique_note_path(&v, "new note"), "new note.md");
        let _ = fs::remove_dir_all(&v);
    }

    #[test]
    fn links_and_graph() {
        let notes = vec![
            Note { path: "Index.md".into(), title: "Index".into(), content: "[[Alpha]] and [[sub/Beta|bee]]\n[md](Alpha.md)\n`[[Ignored]]`\n```\n[[AlsoIgnored]]\n```\n[[Missing]]".into() },
            Note { path: "Alpha.md".into(), title: "Alpha".into(), content: "[[Beta]]" .into() },
            Note { path: "sub/Beta.md".into(), title: "Beta".into(), content: "back to [[Index]]".into() },
        ];
        let targets = extract_links(&notes[0].content);
        assert_eq!(targets, vec!["Alpha", "sub/Beta", "Alpha.md", "Missing"]);
        let g = build_graph(&notes);
        assert_eq!(g.edges.len(), 4);
        assert!(g
            .edges
            .iter()
            .any(|e| e.from == "Index.md" && e.to == "sub/Beta.md"));
        assert!(g
            .edges
            .iter()
            .any(|e| e.from == "sub/Beta.md" && e.to == "Index.md"));
        assert_eq!(g.unresolved.len(), 1);
        assert_eq!(
            g.nodes
                .iter()
                .find(|n| n.path == "Index.md")
                .unwrap()
                .degree,
            3
        );
        assert_eq!(outgoing(&g, "Index.md").len(), 2);
        assert_eq!(backlinks(&g, "Index.md").len(), 1);
        assert_eq!(resolve_target(&g, "Index.md", "Beta"), Some("sub/Beta.md"));
        assert_eq!(
            resolve_target(&g, "sub/Beta.md", "Index.md"),
            Some("Index.md")
        );
        assert_eq!(resolve_target(&g, "Index.md", "Nope"), None);
    }

    #[test]
    fn fuzzy_and_search() {
        assert!(fuzzy_score("idx", "Index").is_some());
        assert!(fuzzy_score("zzz", "Index").is_none());
        let notes = vec![Note {
            path: "a.md".into(),
            title: "Alpha".into(),
            content: "Hello world\nsecond line".into(),
        }];
        assert_eq!(search(&notes, "WORLD")[0].line, 1);
        assert_eq!(search(&notes, "alp")[0].line, 0);
    }
}
