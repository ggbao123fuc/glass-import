//! The native egui UI. Core logic lives in vault.rs / preview.rs so the CLI and MCP
//! server reuse the same code without starting a GUI.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime};

use eframe::egui::{
    self, vec2, Align, Align2, Button, CentralPanel, Color32, CornerRadius, FontId, Frame, Key,
    Label, Layout, Margin, Modifiers, Panel, RichText, ScrollArea, Sense, Stroke, TextEdit,
    TextStyle, Ui,
};

use crate::preview::preview_ui;
use crate::theme::{
    self, ACCENT, ACCENT_BRIGHT, ACCENT_DIM, BG, BG_ACTIVE, BG_HOVER, BG_PANEL, BG_TAB, DIM, FAINT,
    LINE, TEXT,
};
use crate::vault::{
    build_graph, fuzzy_score, load, normalize_rel, resolve_target, save, scan, title_of,
    unique_note_path, Graph, Note, NoteMeta,
};

const AUTOSAVE_IDLE: Duration = Duration::from_millis(650);
const AUTOSAVE_MAX: Duration = Duration::from_millis(4000);
const SCAN_EVERY: Duration = Duration::from_millis(2000);

struct Doc {
    content: String,
    saved: String,
    mtime: Option<SystemTime>,
}

impl Doc {
    fn dirty(&self) -> bool {
        self.content != self.saved
    }
}

struct Pane {
    tabs: Vec<String>,
    active: Option<String>,
    preview: bool,
}

impl Default for Pane {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: None,
            preview: true,
        }
    }
}

enum Act {
    Select(usize, String),
    Close(usize, String),
    NewTab(usize),
    OpenLink(usize, String),
}

#[derive(Default)]
struct PaneOut {
    acts: Vec<Act>,
    changed: bool,
}

struct GraphView {
    pos: HashMap<String, [f32; 2]>,
    filter: String,
    local: bool,
    pan: egui::Vec2,
    zoom: f32,
    hovered: Option<String>,
}

impl Default for GraphView {
    fn default() -> Self {
        Self {
            pos: HashMap::new(),
            filter: String::new(),
            local: false,
            pan: vec2(0.0, 0.0),
            zoom: 1.0,
            hovered: None,
        }
    }
}

fn stable_hash(s: &str) -> u32 {
    let mut h: u32 = 2166136261;
    for b in s.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h
}

impl GraphView {
    /// Deterministic force-directed layout in normalized [-0.88, 0.88] coordinates.
    fn layout(&mut self, graph: &Graph) {
        self.pos.clear();
        let n = graph.nodes.len();
        if n == 0 {
            return;
        }
        let mut p: Vec<[f32; 2]> = (0..n)
            .map(|i| {
                if n == 1 {
                    [0.0, 0.0]
                } else {
                    let angle = i as f32 * 2.399_963
                        + (stable_hash(&graph.nodes[i].path) % 1000) as f32 * 0.001;
                    let r = 0.35 + ((stable_hash(&graph.nodes[i].path) % 97) as f32 / 97.0) * 0.25;
                    [angle.cos() * r, angle.sin() * r]
                }
            })
            .collect();

        // shortcut: O(n^2) force layout is skipped above 400 notes; use a circle instead.
        // Upgrade to Barnes-Hut only if large-vault graph views become a measured bottleneck.
        if (2..=400).contains(&n) {
            let idx: HashMap<&str, usize> = graph
                .nodes
                .iter()
                .enumerate()
                .map(|(i, nd)| (nd.path.as_str(), i))
                .collect();
            let k = (4.0 / n as f32).sqrt();
            let iters = if n <= 60 {
                150
            } else if n <= 180 {
                85
            } else {
                40
            };
            let mut temp = 0.28f32;
            let mut edges_idx: Vec<(usize, usize)> = Vec::with_capacity(graph.edges.len());
            for e in &graph.edges {
                if let (Some(&u), Some(&v)) = (idx.get(e.from.as_str()), idx.get(e.to.as_str())) {
                    edges_idx.push((u, v));
                }
            }
            for _ in 0..iters {
                let mut disp = vec![[0.0f32; 2]; n];
                for i in 0..n {
                    for j in (i + 1)..n {
                        let mut dx = p[i][0] - p[j][0];
                        let mut dy = p[i][1] - p[j][1];
                        let d2 = (dx * dx + dy * dy).max(1e-4);
                        let d = d2.sqrt();
                        if d < 0.02 {
                            // deterministic nudge for coincident nodes
                            dx += 0.011 * ((i + 1) as f32);
                            dy += 0.007 * ((j + 1) as f32);
                        }
                        let f = k * k / d2;
                        let fx = dx * f;
                        let fy = dy * f;
                        disp[i][0] += fx;
                        disp[i][1] += fy;
                        disp[j][0] -= fx;
                        disp[j][1] -= fy;
                    }
                }
                for &(u, v) in &edges_idx {
                    let dx = p[v][0] - p[u][0];
                    let dy = p[v][1] - p[u][1];
                    let d = (dx * dx + dy * dy).max(1e-4).sqrt();
                    let f = d / k;
                    let fx = dx * f;
                    let fy = dy * f;
                    disp[u][0] += fx;
                    disp[u][1] += fy;
                    disp[v][0] -= fx;
                    disp[v][1] -= fy;
                }
                for i in 0..n {
                    let dl = (disp[i][0] * disp[i][0] + disp[i][1] * disp[i][1]).sqrt();
                    if dl > 1e-6 {
                        let step = dl.min(temp);
                        p[i][0] = (p[i][0] + disp[i][0] / dl * step).clamp(-1.2, 1.2);
                        p[i][1] = (p[i][1] + disp[i][1] / dl * step).clamp(-1.2, 1.2);
                    }
                }
                temp = (temp * 0.975).max(0.012);
            }
        } else if n > 1 {
            for i in 0..n {
                let angle = i as f32 / n as f32 * std::f32::consts::TAU;
                p[i] = [angle.cos() * 0.82, angle.sin() * 0.82];
            }
        }

        if n > 1 {
            let (mut min_x, mut max_x, mut min_y, mut max_y) =
                (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
            for q in &p {
                min_x = min_x.min(q[0]);
                max_x = max_x.max(q[0]);
                min_y = min_y.min(q[1]);
                max_y = max_y.max(q[1]);
            }
            let cx = (min_x + max_x) * 0.5;
            let cy = (min_y + max_y) * 0.5;
            let span = (max_x - min_x).max(max_y - min_y).max(0.05);
            let s = 1.76 / span;
            for q in &mut p {
                q[0] = ((q[0] - cx) * s).clamp(-0.9, 0.9);
                q[1] = ((q[1] - cy) * s).clamp(-0.9, 0.9);
            }
        }

        for (i, node) in graph.nodes.iter().enumerate() {
            self.pos.insert(node.path.clone(), p[i]);
        }
        if let Some(h) = &self.hovered {
            if !self.pos.contains_key(h) {
                self.hovered = None;
            }
        }
    }
}

pub struct GlassApp {
    vault: PathBuf,
    notes: Vec<NoteMeta>,
    docs: HashMap<String, Doc>,
    panes: Vec<Pane>,
    active_pane: usize,
    sidebar_open: bool,
    filter: String,
    focus_search: bool,
    show_graph: bool,
    graph: Graph,
    gview: GraphView,
    status: String,
    last_edit: Option<Instant>,
    dirty_since: Option<Instant>,
    last_scan: Instant,
    shot: Option<String>,
    frame: u32,
}

impl GlassApp {
    pub fn new(cc: &eframe::CreationContext<'_>, vault: PathBuf, open: Option<String>) -> Self {
        theme::apply(&cc.egui_ctx);
        let _ = fs::create_dir_all(&vault);
        let vault = fs::canonicalize(&vault).unwrap_or(vault);
        let notes = scan(&vault).unwrap_or_default();
        let mut app = Self {
            vault,
            notes,
            docs: HashMap::new(),
            panes: vec![Pane::default()],
            active_pane: 0,
            sidebar_open: true,
            filter: String::new(),
            focus_search: false,
            show_graph: false,
            graph: Graph::default(),
            gview: GraphView::default(),
            status: String::new(),
            last_edit: None,
            dirty_since: None,
            last_scan: Instant::now(),
            shot: std::env::var("GLASS_SHOT").ok(),
            frame: 0,
        };
        app.rebuild_graph();
        let first = open.or_else(|| {
            app.notes
                .iter()
                .find(|n| matches!(n.path.to_lowercase().as_str(), "index.md" | "readme.md"))
                .or_else(|| app.notes.first())
                .map(|n| n.path.clone())
        });
        if let Some(path) = first {
            app.open_in(0, &path);
        }
        // Internal hook for automated screenshots/smoke tests, e.g. GLASS_START=read,split.
        for part in std::env::var("GLASS_START").unwrap_or_default().split(',') {
            match part.trim() {
                "graph" => app.show_graph = true,
                "read" => {
                    for pane in &mut app.panes {
                        pane.preview = true;
                    }
                }
                "split" => app.toggle_split(),
                _ => {}
            }
        }
        app
    }

    fn rescan(&mut self) {
        if let Ok(notes) = scan(&self.vault) {
            self.notes = notes;
        }
    }

    fn active_path(&self) -> Option<String> {
        self.panes
            .get(self.active_pane)
            .and_then(|p| p.active.clone())
    }

    fn open_in(&mut self, pane_idx: usize, rel: &str) {
        let path = normalize_rel(rel).unwrap_or_else(|_| rel.to_string());
        if !self.docs.contains_key(&path) {
            match load(&self.vault, &path) {
                Ok(content) => {
                    let mtime = fs::metadata(self.vault.join(&path))
                        .ok()
                        .and_then(|m| m.modified().ok());
                    self.docs.insert(
                        path.clone(),
                        Doc {
                            saved: content.clone(),
                            content,
                            mtime,
                        },
                    );
                }
                Err(e) => {
                    self.status = format!("Cannot open {path}: {e}");
                    return;
                }
            }
        }
        let idx = pane_idx.min(self.panes.len() - 1);
        let pane = &mut self.panes[idx];
        if !pane.tabs.iter().any(|t| t == &path) {
            pane.tabs.push(path.clone());
        }
        pane.active = Some(path);
        self.active_pane = idx;
        self.show_graph = false;
    }

    fn new_note_in(&mut self, pane_idx: usize) {
        let rel = unique_note_path(&self.vault, "Untitled");
        let title = title_of(&rel);
        let content = format!("# {title}\n\n");
        if let Err(e) = save(&self.vault, &rel, &content) {
            self.status = format!("Cannot create note: {e}");
            return;
        }
        let mtime = fs::metadata(self.vault.join(&rel))
            .ok()
            .and_then(|m| m.modified().ok());
        self.docs.insert(
            rel.clone(),
            Doc {
                saved: content.clone(),
                content,
                mtime,
            },
        );
        self.rescan();
        self.open_in(pane_idx, &rel);
        if let Some(pane) = self.panes.get_mut(pane_idx) {
            pane.preview = false;
        }
        self.rebuild_graph();
        self.status = format!("Created {rel}");
    }

    fn save_doc(&mut self, path: &str) -> bool {
        let Some(doc) = self.docs.get(path) else {
            return false;
        };
        if !doc.dirty() {
            return false;
        }
        let content = doc.content.clone();
        match save(&self.vault, path, &content) {
            Ok(_) => {
                let mtime = fs::metadata(self.vault.join(path))
                    .ok()
                    .and_then(|m| m.modified().ok());
                if let Some(doc) = self.docs.get_mut(path) {
                    doc.saved = content;
                    doc.mtime = mtime;
                }
                true
            }
            Err(e) => {
                self.status = format!("Save failed for {path}: {e}");
                false
            }
        }
    }

    /// Save every dirty buffer, then rescan metadata and refresh the graph.
    fn save_dirty(&mut self) {
        let dirty: Vec<String> = self
            .docs
            .iter()
            .filter(|(_, d)| d.dirty())
            .map(|(p, _)| p.clone())
            .collect();
        if dirty.is_empty() {
            return;
        }
        let mut any = false;
        for path in dirty {
            any |= self.save_doc(&path);
        }
        if any {
            self.rescan();
            self.rebuild_graph();
            self.status = format!("Saved {}", self.now_label());
        }
    }

    fn now_label(&self) -> String {
        let secs = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        format!("{:02}:{:02}", (secs / 60) % 60, secs % 60)
    }

    fn rebuild_graph(&mut self) {
        let mut all = Vec::with_capacity(self.notes.len() + self.docs.len());
        let mut seen = HashSet::new();
        for meta in &self.notes {
            let content = match self.docs.get(&meta.path) {
                Some(doc) => doc.content.clone(),
                None => match load(&self.vault, &meta.path) {
                    Ok(c) => c,
                    Err(_) => continue,
                },
            };
            seen.insert(meta.path.clone());
            all.push(Note {
                path: meta.path.clone(),
                title: meta.title.clone(),
                content,
            });
        }
        for (path, doc) in &self.docs {
            if !seen.contains(path) {
                all.push(Note {
                    path: path.clone(),
                    title: title_of(path),
                    content: doc.content.clone(),
                });
            }
        }
        self.graph = build_graph(&all);
        self.gview.layout(&self.graph);
    }

    fn close_tab(&mut self, pane_idx: usize, path: &str) {
        let Some(pane) = self.panes.get_mut(pane_idx) else {
            return;
        };
        let Some(pos) = pane.tabs.iter().position(|p| p == path) else {
            return;
        };
        pane.tabs.remove(pos);
        if pane.active.as_deref() == Some(path) {
            pane.active = if pane.tabs.is_empty() {
                None
            } else {
                Some(pane.tabs[pos.min(pane.tabs.len() - 1)].clone())
            };
        }
        if pane_idx > 0 && pane.tabs.is_empty() {
            self.panes.remove(pane_idx);
            self.active_pane = 0;
        } else if self.active_pane >= self.panes.len() {
            self.active_pane = self.panes.len() - 1;
        }
        let still_open = self.panes.iter().any(|p| p.tabs.iter().any(|t| t == path));
        if !still_open {
            let dirty = self.docs.get(path).is_some_and(|d| d.dirty());
            if !dirty || self.save_doc(path) {
                self.docs.remove(path);
            }
        }
    }

    fn toggle_split(&mut self) {
        if self.panes.len() == 1 {
            let Some(active) = self.panes[0].active.clone() else {
                self.status = "Open a note before splitting".into();
                return;
            };
            let mut right = Pane {
                preview: self.panes[0].preview,
                ..Pane::default()
            };
            right.tabs.push(active.clone());
            right.active = Some(active);
            self.panes.push(right);
            self.active_pane = 1;
        } else {
            let right = self.panes.pop().unwrap();
            let left = &mut self.panes[0];
            for tab in right.tabs {
                if !left.tabs.contains(&tab) {
                    left.tabs.push(tab);
                }
            }
            if left.active.is_none() {
                left.active = right.active.or_else(|| left.tabs.first().cloned());
            }
            self.active_pane = 0;
        }
    }

    fn open_link(&mut self, pane_idx: usize, source: &str, target: &str) {
        let target = target.trim();
        if target.is_empty() {
            return;
        }
        if let Some(path) = resolve_target(&self.graph, source, target) {
            let path = path.to_string();
            self.open_in(pane_idx, &path);
            return;
        }
        // Unresolved link: create the target note, like Obsidian, but without a modal.
        let clean = target.split('#').next().unwrap_or("").trim();
        if clean.is_empty() {
            return;
        }
        if let Some(ext) = std::path::Path::new(clean)
            .extension()
            .and_then(|e| e.to_str())
        {
            if !ext.eq_ignore_ascii_case("md") {
                self.status = format!("Unsupported attachment link: {clean}");
                return;
            }
        }
        let rel = match normalize_rel(clean) {
            Ok(r) => r,
            Err(_) => unique_note_path(&self.vault, &clean.replace(['/', '\\'], "-")),
        };
        if !self.vault.join(&rel).exists() {
            let title = title_of(&rel);
            let content = format!("# {title}\n\n");
            if let Err(e) = save(&self.vault, &rel, &content) {
                self.status = format!("Cannot create {rel}: {e}");
                return;
            }
        }
        self.rescan();
        self.docs.remove(&rel); // load fresh from disk
        self.open_in(pane_idx, &rel);
        if let Some(pane) = self.panes.get_mut(pane_idx) {
            pane.preview = false;
        }
        self.rebuild_graph();
    }

    fn poll_disk(&mut self, ctx: &egui::Context) {
        if self.last_scan.elapsed() < SCAN_EVERY {
            return;
        }
        self.last_scan = Instant::now();
        let Ok(notes) = scan(&self.vault) else { return };
        let mut changed = notes.len() != self.notes.len();
        if !changed {
            for (a, b) in notes.iter().zip(self.notes.iter()) {
                if a.path != b.path || a.modified != b.modified {
                    changed = true;
                    break;
                }
            }
        }
        if !changed {
            return;
        }
        self.notes = notes;
        let paths: Vec<String> = self.docs.keys().cloned().collect();
        for path in paths {
            let disk_mtime = fs::metadata(self.vault.join(&path))
                .ok()
                .and_then(|m| m.modified().ok());
            let Some(doc) = self.docs.get_mut(&path) else {
                continue;
            };
            if disk_mtime.is_none() || disk_mtime == doc.mtime || doc.dirty() {
                continue;
            }
            if let Ok(content) = load(&self.vault, &path) {
                doc.saved = content.clone();
                doc.content = content;
                doc.mtime = disk_mtime;
            }
        }
        self.rebuild_graph();
        ctx.request_repaint();
    }

    fn apply(&mut self, act: Act) {
        match act {
            Act::Select(pane, path) => {
                if let Some(p) = self.panes.get_mut(pane) {
                    p.active = Some(path);
                    self.active_pane = pane;
                }
            }
            Act::Close(pane, path) => self.close_tab(pane, &path),
            Act::NewTab(pane) => {
                self.active_pane = pane.min(self.panes.len() - 1);
                self.new_note_in(self.active_pane);
            }
            Act::OpenLink(pane, target) => {
                self.active_pane = pane.min(self.panes.len() - 1);
                let src = self.active_path().unwrap_or_default();
                self.open_link(self.active_pane, &src, &target);
            }
        }
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        let (save, read, files, graph, palette, new, close, split) = ctx.input_mut(|i| {
            (
                i.consume_key(Modifiers::COMMAND, Key::S),
                i.consume_key(Modifiers::COMMAND, Key::E),
                i.consume_key(Modifiers::COMMAND, Key::B),
                i.consume_key(Modifiers::COMMAND, Key::G),
                i.consume_key(Modifiers::COMMAND, Key::P),
                i.consume_key(Modifiers::COMMAND, Key::N),
                i.consume_key(Modifiers::COMMAND, Key::W),
                i.consume_key(Modifiers::COMMAND, Key::Backslash),
            )
        });
        if save {
            self.save_dirty();
            self.last_edit = None;
            self.dirty_since = None;
        }
        if read {
            if let Some(p) = self.panes.get_mut(self.active_pane) {
                p.preview = !p.preview;
                self.show_graph = false;
            }
        }
        if files {
            self.sidebar_open = !self.sidebar_open;
        }
        if graph {
            self.show_graph = !self.show_graph;
        }
        if palette {
            self.sidebar_open = true;
            self.focus_search = true;
        }
        if new {
            self.new_note_in(self.active_pane);
        }
        if close {
            if let Some(path) = self.active_path() {
                let pane = self.active_pane;
                self.close_tab(pane, &path);
            }
        }
        if split {
            self.toggle_split();
        }
    }

    fn top_bar(&mut self, ui: &mut Ui) {
        let (dirty, preview, has_note) = {
            let pane = &self.panes[self.active_pane];
            let dirty = self
                .docs
                .get(pane.active.as_deref().unwrap_or(""))
                .is_some_and(|d| d.dirty());
            (dirty, pane.preview, pane.active.is_some())
        };
        let mut toggle_sidebar = false;
        let mut new_note = false;
        let mut toggle_graph = false;
        let mut set_preview: Option<bool> = None;
        let mut split = false;
        let vault_name = self
            .vault
            .file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| "vault".into());
        let status = if dirty {
            format!("unsaved  {}", self.status)
        } else if !self.status.is_empty() {
            self.status.clone()
        } else {
            "saved".to_string()
        };

        Panel::top("top")
            .exact_size(38.0)
            .frame(Frame::new().fill(BG_PANEL).inner_margin(Margin {
                left: 12,
                right: 12,
                top: 5,
                bottom: 5,
            }))
            .show(ui, |ui| {
                ui.horizontal_centered(|ui| {
                    let (dot, _) = ui.allocate_exact_size(vec2(10.0, 10.0), Sense::hover());
                    ui.painter().circle_filled(dot.center(), 4.0, ACCENT);
                    ui.label(RichText::new("glass").strong().color(TEXT).size(15.0));
                    ui.label(RichText::new(vault_name.as_str()).color(DIM).size(12.5));
                    ui.add_space(4.0);
                    if ui
                        .selectable_label(self.sidebar_open, "Files")
                        .on_hover_text("Toggle file list (Ctrl+B)")
                        .clicked()
                    {
                        toggle_sidebar = true;
                    }
                    if ui
                        .button("+ Note")
                        .on_hover_text("New note (Ctrl+N)")
                        .clicked()
                    {
                        new_note = true;
                    }

                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let color = if dirty { ACCENT } else { FAINT };
                        ui.label(RichText::new(status.as_str()).color(color).size(11.5));
                        ui.add_space(2.0);
                        if ui
                            .selectable_label(self.show_graph, "Graph")
                            .on_hover_text("Link graph (Ctrl+G)")
                            .clicked()
                        {
                            toggle_graph = true;
                        }
                        if !self.show_graph && has_note {
                            let split_on = self.panes.len() > 1;
                            if ui
                                .selectable_label(preview, "Read")
                                .on_hover_text("Preview mode (Ctrl+E)")
                                .clicked()
                            {
                                set_preview = Some(true);
                            }
                            if ui
                                .selectable_label(!preview, "Edit")
                                .on_hover_text("Edit mode (Ctrl+E)")
                                .clicked()
                            {
                                set_preview = Some(false);
                            }
                            if ui
                                .selectable_label(split_on, "Split")
                                .on_hover_text("Side-by-side panes (Ctrl+\\)")
                                .clicked()
                            {
                                split = true;
                            }
                        }
                    });
                });
            });

        if toggle_sidebar {
            self.sidebar_open = !self.sidebar_open;
        }
        if new_note {
            self.new_note_in(self.active_pane);
        }
        if toggle_graph {
            self.show_graph = !self.show_graph;
        }
        if let Some(p) = set_preview {
            if let Some(pane) = self.panes.get_mut(self.active_pane) {
                pane.preview = p;
            }
            self.show_graph = false;
        }
        if split {
            self.toggle_split();
        }
    }

    fn sidebar(&mut self, ui: &mut Ui) {
        let q = self.filter.trim().to_lowercase();
        let mut order: Vec<(usize, i32)> = self
            .notes
            .iter()
            .enumerate()
            .filter_map(|(i, n)| {
                if q.is_empty() {
                    Some((i, 0))
                } else {
                    fuzzy_score(&q, &n.title)
                        .or_else(|| fuzzy_score(&q, &n.path))
                        .map(|s| (i, s))
                }
            })
            .collect();
        if !q.is_empty() {
            order.sort_by(|a, b| {
                b.1.cmp(&a.1).then_with(|| {
                    self.notes[a.0]
                        .title
                        .to_lowercase()
                        .cmp(&self.notes[b.0].title.to_lowercase())
                })
            });
        }
        let active_now = self.active_path();
        let other_now = if self.panes.len() > 1 {
            self.panes[1 - self.active_pane].active.clone()
        } else {
            None
        };
        let total = self.notes.len();
        let mut open_req: Option<(String, bool)> = None;
        let mut enter = false;

        Panel::left("files")
            .exact_size(236.0)
            .resizable(false)
            .frame(
                Frame::new()
                    .fill(BG_PANEL)
                    .inner_margin(Margin {
                        left: 10,
                        right: 8,
                        top: 9,
                        bottom: 6,
                    })
                    .stroke(Stroke::new(1.0, LINE)),
            )
            .show(ui, |ui| {
                let resp = ui.add(
                    TextEdit::singleline(&mut self.filter)
                        .hint_text("Filter notes  (Ctrl+P)")
                        .desired_width(f32::INFINITY)
                        .margin(Margin {
                            left: 8,
                            right: 8,
                            top: 5,
                            bottom: 5,
                        })
                        .background_color(BG_TAB)
                        .text_color(TEXT),
                );
                if self.focus_search {
                    resp.request_focus();
                    self.focus_search = false;
                }
                if resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
                    enter = true;
                }
                ui.add_space(4.0);

                let list_h = (ui.available_height() - 22.0).max(40.0);
                ScrollArea::vertical()
                    .id_salt("file_list")
                    .max_height(list_h)
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if order.is_empty() {
                            ui.add_space(8.0);
                            ui.label(RichText::new("No notes match.").color(FAINT).size(12.0));
                        }
                        for (idx, _) in &order {
                            let note = &self.notes[*idx];
                            let selected = active_now.as_deref() == Some(note.path.as_str());
                            let in_other = other_now.as_deref() == Some(note.path.as_str());
                            let (rect, resp) = ui.allocate_exact_size(
                                vec2(ui.available_width(), 27.0),
                                Sense::click(),
                            );
                            let hovered = resp.hovered();
                            if selected {
                                ui.painter().rect_filled(
                                    rect.shrink(1.0),
                                    CornerRadius::same(6),
                                    BG_ACTIVE,
                                );
                            } else if hovered {
                                ui.painter().rect_filled(
                                    rect.shrink(1.0),
                                    CornerRadius::same(6),
                                    BG_HOVER,
                                );
                            }
                            let title_color = if selected {
                                ACCENT_BRIGHT
                            } else if hovered {
                                TEXT
                            } else {
                                Color32::from_rgb(200, 200, 200)
                            };
                            let title = elide(&note.title, 19);
                            ui.painter().text(
                                egui::pos2(rect.left() + 8.0, rect.center().y),
                                Align2::LEFT_CENTER,
                                title,
                                FontId::proportional(13.5),
                                title_color,
                            );
                            let folder = note.path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
                            if !folder.is_empty() {
                                ui.painter().text(
                                    egui::pos2(rect.right() - 7.0, rect.center().y + 0.5),
                                    Align2::RIGHT_CENTER,
                                    elide(folder, 10),
                                    FontId::proportional(10.5),
                                    if selected { ACCENT_DIM } else { FAINT },
                                );
                            }
                            if in_other && !selected {
                                ui.painter().circle_filled(
                                    egui::pos2(rect.left() + 2.5, rect.center().y),
                                    2.0,
                                    ACCENT_DIM,
                                );
                            }
                            let clicked = resp.clicked();
                            let _ = resp.on_hover_text(format!(
                                "{}\nClick: open · Shift+click: other pane",
                                note.path
                            ));
                            if clicked {
                                let shift = ui.input(|i| i.modifiers.shift);
                                open_req = Some((note.path.clone(), shift));
                            }
                        }
                    });

                ui.add_space(2.0);
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("{total} notes"))
                            .color(FAINT)
                            .size(11.0),
                    );
                    if self.panes.len() > 1 {
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new("shift+click = other pane")
                                    .color(FAINT)
                                    .size(10.5),
                            );
                        });
                    }
                });
            });

        if let Some((path, use_other)) = open_req {
            let target_pane = if use_other {
                1 - self.active_pane
            } else {
                self.active_pane
            };
            self.open_in(target_pane, &path);
            if use_other {
                self.active_pane = 1 - target_pane;
            }
        } else if enter {
            if let Some((idx, _)) = order.first() {
                let path = self.notes[*idx].path.clone();
                let pane = self.active_pane;
                self.open_in(pane, &path);
            }
        }
    }

    fn central(&mut self, ui: &mut Ui) {
        let mut acts: Vec<Act> = Vec::new();
        let mut changed = false;
        let mut graph_open: Option<String> = None;

        CentralPanel::default()
            .frame(Frame::new().fill(BG))
            .show(ui, |ui| {
                if self.show_graph {
                    graph_open = self.graph_ui(ui);
                    return;
                }
                if self.panes.len() == 1 {
                    let out = pane_ui(ui, 0, &self.panes[0], &mut self.docs, &self.graph);
                    acts.extend(out.acts);
                    changed |= out.changed;
                } else {
                    let total_w = ui.available_width();
                    let h = ui.available_height();
                    let w = ((total_w - 1.0) * 0.5).floor().max(120.0);
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.allocate_ui_with_layout(
                            vec2(w, h),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(w);
                                let out =
                                    pane_ui(ui, 0, &self.panes[0], &mut self.docs, &self.graph);
                                acts.extend(out.acts);
                                changed |= out.changed;
                            },
                        );
                        let (rect, _) = ui.allocate_exact_size(vec2(1.0, h), Sense::hover());
                        ui.painter().rect_filled(rect, 0, LINE);
                        ui.allocate_ui_with_layout(
                            vec2(w, h),
                            Layout::top_down(Align::LEFT),
                            |ui| {
                                ui.set_width(w);
                                let out =
                                    pane_ui(ui, 1, &self.panes[1], &mut self.docs, &self.graph);
                                acts.extend(out.acts);
                                changed |= out.changed;
                            },
                        );
                    });
                }
            });

        if let Some(target) = graph_open {
            let pane = self.active_pane;
            let src = self.active_path().unwrap_or_default();
            self.open_link(pane, &src, &target);
        }
        for act in acts {
            self.apply(act);
        }
        if changed {
            let now = Instant::now();
            self.last_edit = Some(now);
            if self.dirty_since.is_none() {
                self.dirty_since = Some(now);
            }
        }
    }

    fn graph_ui(&mut self, ui: &mut Ui) -> Option<String> {
        let mut open = None;
        let active = self.active_path();

        // Slim control row (not a persistent bar: only inside graph view).
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(10.0);
            ui.add(
                TextEdit::singleline(&mut self.gview.filter)
                    .hint_text("Filter graph")
                    .desired_width(190.0)
                    .margin(Margin {
                        left: 8,
                        right: 8,
                        top: 4,
                        bottom: 4,
                    })
                    .background_color(BG_TAB)
                    .text_color(TEXT),
            );
            ui.add_space(2.0);
            if ui
                .selectable_label(!self.gview.local, "All")
                .on_hover_text("Whole vault")
                .clicked()
            {
                self.gview.local = false;
            }
            if ui
                .selectable_label(self.gview.local, "Local")
                .on_hover_text("Active note + direct neighbors")
                .clicked()
            {
                self.gview.local = true;
            }
            if ui
                .small_button("Reset")
                .on_hover_text("Reset pan and zoom")
                .clicked()
            {
                self.gview.pan = vec2(0.0, 0.0);
                self.gview.zoom = 1.0;
            }
            ui.label(
                RichText::new(format!(
                    "{} notes · {} links",
                    self.graph.nodes.len(),
                    self.graph.edges.len()
                ))
                .color(FAINT)
                .size(11.5),
            );
            if !self.graph.unresolved.is_empty() {
                ui.label(
                    RichText::new(format!("· {} unresolved", self.graph.unresolved.len()))
                        .color(ACCENT_DIM)
                        .size(11.5),
                )
                .on_hover_text(
                    self.graph
                        .unresolved
                        .iter()
                        .take(12)
                        .map(|(from, to)| format!("{from} -> {to}"))
                        .collect::<Vec<_>>()
                        .join("\n"),
                );
            }
        });
        ui.add_space(4.0);

        let canvas = ui.available_size();
        let (response, painter) = ui.allocate_painter(canvas, Sense::click_and_drag());
        let rect = response.rect;
        painter.rect_filled(rect, 0, BG);
        let graph = &self.graph;
        let gv = &mut self.gview;

        let index: HashMap<&str, usize> = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| (n.path.as_str(), i))
            .collect();
        let active_idx = active.as_deref().and_then(|p| index.get(p).copied());
        let local_set: Option<HashSet<usize>> = if gv.local {
            active_idx.map(|a| {
                let mut set = HashSet::new();
                set.insert(a);
                for e in &graph.edges {
                    if let (Some(&u), Some(&v)) =
                        (index.get(e.from.as_str()), index.get(e.to.as_str()))
                    {
                        if u == a {
                            set.insert(v);
                        }
                        if v == a {
                            set.insert(u);
                        }
                    }
                }
                set
            })
        } else {
            None
        };
        let q = gv.filter.trim().to_lowercase();
        let show: Vec<bool> = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, _)| local_set.as_ref().is_none_or(|s| s.contains(&i)))
            .collect();
        let hi: Vec<bool> = graph
            .nodes
            .iter()
            .enumerate()
            .map(|(i, n)| {
                show[i]
                    && (q.is_empty()
                        || fuzzy_score(&q, &n.title).is_some()
                        || n.path.to_lowercase().contains(&q))
            })
            .collect();

        let zoom_changed = if response.hovered() {
            let (scroll, pinch) = ui.input(|i| (i.smooth_scroll_delta.y, i.zoom_delta()));
            if scroll.abs() > 0.01 {
                gv.zoom = (gv.zoom * (scroll * 0.0015).exp()).clamp(0.25, 5.0);
                true
            } else if (pinch - 1.0).abs() > 0.001 {
                gv.zoom = (gv.zoom * pinch).clamp(0.25, 5.0);
                true
            } else {
                false
            }
        } else {
            false
        };
        let _ = zoom_changed;
        if response.dragged() {
            gv.pan += response.drag_delta();
        }

        // Stable screen positions for this frame.
        let center = rect.center() + gv.pan;
        let radius = rect.width().min(rect.height()) * 0.43 * gv.zoom;
        let mut screen: Vec<egui::Pos2> = Vec::with_capacity(graph.nodes.len());
        for n in &graph.nodes {
            let p = gv.pos.get(&n.path).copied().unwrap_or([0.0, 0.0]);
            screen.push(center + vec2(p[0] * radius, p[1] * radius));
        }
        let node_radius = |i: usize| -> f32 {
            let deg = graph.nodes[i].degree as f32;
            (4.0 + deg.sqrt() * 1.45).clamp(4.0, 11.0)
        };
        let pointer = response.hover_pos();
        let mut hovered: Option<usize> = None;
        if let Some(p) = pointer {
            let mut best = f32::INFINITY;
            for (i, pos) in screen.iter().enumerate() {
                if !show[i] {
                    continue;
                }
                let d = pos.distance(p);
                if d <= node_radius(i) + 6.0 && d < best {
                    best = d;
                    hovered = Some(i);
                }
            }
        }
        gv.hovered = hovered.map(|i| graph.nodes[i].path.clone());

        // Edges first, dimmed unless relevant.
        for e in &graph.edges {
            let (Some(&u), Some(&v)) = (index.get(e.from.as_str()), index.get(e.to.as_str()))
            else {
                continue;
            };
            if !show[u] || !show[v] {
                continue;
            }
            let q = q.as_str();
            if !q.is_empty() && !(hi[u] || hi[v]) {
                continue;
            }
            let incident = hovered.is_some_and(|h| h == u || h == v)
                || active_idx.is_some_and(|a| a == u || a == v);
            let alpha = if !q.is_empty() && !(hi[u] && hi[v]) {
                22
            } else if incident {
                170
            } else {
                58
            };
            let color = Color32::from_rgba_unmultiplied(170, 170, 170, alpha);
            painter.line_segment(
                [screen[u], screen[v]],
                Stroke::new(if incident { 1.5 } else { 1.0 }, color),
            );
        }

        // Nodes and labels.
        let show_labels = graph.nodes.len() <= 70 || !q.is_empty() || hovered.is_some();
        for (i, n) in graph.nodes.iter().enumerate() {
            if !show[i] {
                continue;
            }
            let pos = screen[i];
            let r = node_radius(i);
            let focus = hi[i];
            let is_active = active_idx == Some(i);
            let is_hover = hovered == Some(i);
            let base = shade_for(&n.path);
            let color = if !focus {
                Color32::from_rgba_unmultiplied(110, 110, 110, 90)
            } else if is_active || is_hover {
                ACCENT_BRIGHT
            } else {
                base
            };
            if is_active || is_hover {
                painter.circle_filled(
                    pos,
                    r + 4.5,
                    Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                );
            }
            painter.circle_filled(pos, r, color);
            if is_active || is_hover {
                painter.circle_stroke(pos, r + 2.5, Stroke::new(1.2, ACCENT_BRIGHT));
            }
            let labelled = show_labels || is_active || is_hover || n.degree >= 4;
            if labelled && focus {
                painter.text(
                    pos + vec2(0.0, r + 7.0),
                    Align2::CENTER_TOP,
                    elide(&n.title, 20),
                    FontId::proportional(if is_active || is_hover { 12.5 } else { 11.0 }),
                    if is_active || is_hover {
                        TEXT
                    } else {
                        Color32::from_rgb(180, 180, 180)
                    },
                );
            }
        }

        if graph.nodes.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "No notes yet.  Press Ctrl+N to create one.",
                FontId::proportional(14.0),
                DIM,
            );
        } else {
            let hint = if let Some(h) = hovered {
                let n = &graph.nodes[h];
                format!("{}  ·  {} links", n.title, n.degree)
            } else {
                "scroll: zoom  ·  drag: pan  ·  click: open".to_string()
            };
            painter.text(
                egui::pos2(rect.left() + 12.0, rect.bottom() - 9.0),
                Align2::LEFT_BOTTOM,
                hint,
                FontId::proportional(11.0),
                if hovered.is_some() { TEXT } else { FAINT },
            );
        }

        if response.clicked() {
            if let Some(i) = hovered {
                open = Some(graph.nodes[i].path.clone());
            }
        }
        open
    }
}

impl eframe::App for GlassApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        if ctx.input(|i| i.viewport().close_requested()) {
            self.save_dirty();
        }
        self.shortcuts(&ctx);
        self.poll_disk(&ctx);
        if let (Some(last), Some(since)) = (self.last_edit, self.dirty_since) {
            if last.elapsed() >= AUTOSAVE_IDLE || since.elapsed() >= AUTOSAVE_MAX {
                self.save_dirty();
                self.last_edit = None;
                self.dirty_since = None;
            }
        }
        self.top_bar(ui);
        if self.sidebar_open {
            self.sidebar(ui);
        }
        self.central(ui);
        if self.last_edit.is_some() || self.gview.hovered.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if let Some(path) = self.shot.clone() {
            self.frame += 1;
            if self.frame == 2 {
                ctx.request_screenshot(move |img| {
                    let [w, h] = img.resolution();
                    let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
                    for px in img.pixels() {
                        out.extend_from_slice(&[px.r(), px.g(), px.b()]);
                    }
                    let _ = fs::write(&path, out);
                    std::process::exit(0);
                });
            }
            ctx.request_repaint();
        }
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.save_dirty();
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let c = BG;
        [
            c.r() as f32 / 255.0,
            c.g() as f32 / 255.0,
            c.b() as f32 / 255.0,
            1.0,
        ]
    }
}

fn elide(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars.saturating_sub(1)).collect();
    out.push('…');
    out
}

/// Folder-stable gray shade, so notes in the same area of the vault share a tint.
fn shade_for(path: &str) -> Color32 {
    let key = path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
    let mut h: u32 = 2166136261;
    for b in key.bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    const PALETTE: [Color32; 5] = [
        Color32::from_rgb(238, 238, 238),
        Color32::from_rgb(206, 206, 206),
        Color32::from_rgb(172, 172, 172),
        Color32::from_rgb(140, 140, 140),
        Color32::from_rgb(112, 112, 112),
    ];
    PALETTE[(h as usize) % PALETTE.len()]
}

fn pane_ui(
    ui: &mut Ui,
    idx: usize,
    pane: &Pane,
    docs: &mut HashMap<String, Doc>,
    graph: &Graph,
) -> PaneOut {
    let mut out = PaneOut::default();

    Frame::new()
        .fill(BG_TAB)
        .inner_margin(Margin {
            left: 6,
            right: 6,
            top: 3,
            bottom: 3,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let tabs_w = (ui.available_width() - 28.0).max(40.0);
                ScrollArea::horizontal()
                    .id_salt(("tab_strip", idx))
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
                    .max_width(tabs_w)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 3.0;
                            for path in &pane.tabs {
                                let active = pane.active.as_deref() == Some(path.as_str());
                                Frame::new()
                                    .fill(if active {
                                        BG_ACTIVE
                                    } else {
                                        Color32::TRANSPARENT
                                    })
                                    .corner_radius(CornerRadius::same(6))
                                    .inner_margin(Margin {
                                        left: 8,
                                        right: 2,
                                        top: 2,
                                        bottom: 2,
                                    })
                                    .show(ui, |ui| {
                                        ui.spacing_mut().item_spacing.x = 1.0;
                                        ui.horizontal(|ui| {
                                            let title = elide(&title_of(path), 22);
                                            let tab = ui.add(
                                                Label::new(
                                                    RichText::new(title)
                                                        .color(if active { TEXT } else { DIM })
                                                        .size(12.5),
                                                )
                                                .sense(Sense::click()),
                                            );
                                            if tab.clicked() {
                                                out.acts.push(Act::Select(idx, path.clone()));
                                            }
                                            let tab = tab.on_hover_text(path);
                                            let _ = tab;
                                            let close = ui.add(
                                                Button::new(
                                                    RichText::new("x")
                                                        .color(if active { DIM } else { FAINT })
                                                        .size(10.5),
                                                )
                                                .frame(false)
                                                .min_size(vec2(16.0, 16.0)),
                                            );
                                            if close.on_hover_text("Close tab (Ctrl+W)").clicked() {
                                                out.acts.push(Act::Close(idx, path.clone()));
                                            }
                                        });
                                    });
                            }
                        });
                    });
                let plus = ui.add(
                    Button::new(RichText::new("+").color(DIM).size(14.0))
                        .frame(false)
                        .min_size(vec2(20.0, 20.0)),
                );
                if plus.on_hover_text("New note (Ctrl+N)").clicked() {
                    out.acts.push(Act::NewTab(idx));
                }
            });
        });

    let (line, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(line, 0, LINE);

    if let Some(path) = pane.active.clone() {
        if let Some(doc) = docs.get_mut(&path) {
            if pane.preview {
                if let Some(target) = preview_ui(
                    ui,
                    &doc.content,
                    graph,
                    &path,
                    ("preview", idx, path.as_str()),
                ) {
                    out.acts.push(Act::OpenLink(idx, target));
                }
            } else {
                let resp = editor_ui(ui, doc, ("editor", idx, path.as_str()));
                if resp.changed() {
                    out.changed = true;
                }
            }
        } else {
            empty_state(ui, "Note is not loaded.");
        }
    } else {
        empty_state(ui, "No note open.  Click a note in Files, or press Ctrl+N.");
    }
    out
}

fn empty_state(ui: &mut Ui, msg: &str) {
    ui.centered_and_justified(|ui| {
        ui.label(RichText::new(msg).color(DIM).size(14.0));
    });
}

fn editor_ui(
    ui: &mut Ui,
    doc: &mut Doc,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Response {
    ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            theme::content_column(ui, 900.0, |ui| {
                ui.add_space(14.0);
                let resp = ui.add(
                    TextEdit::multiline(&mut doc.content)
                        .code_editor()
                        .font(TextStyle::Monospace)
                        .desired_width(f32::INFINITY)
                        .desired_rows(32)
                        .frame(Frame::NONE)
                        .margin(Margin::ZERO)
                        .lock_focus(true),
                );
                ui.add_space(40.0);
                resp
            })
        })
        .inner
}
