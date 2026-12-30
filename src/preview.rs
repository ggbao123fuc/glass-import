//! Markdown + wikilink preview renderer built directly on egui widgets.

use crate::theme::{self, ACCENT, ACCENT_BRIGHT, ACCENT_DIM, CODE_BG, DIM, FAINT, LINE, TEXT};
use crate::vault::{backlinks, resolve_target, title_for, Graph};
use eframe::egui::{self, Color32, Frame, Margin, RichText, ScrollArea, Ui};
use pulldown_cmark::{CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

#[derive(Clone, Default)]
struct Run {
    text: String,
    bold: bool,
    italic: bool,
    code: bool,
    strike: bool,
    link: Option<String>,
    image: bool,
}

struct State {
    runs: Vec<Run>,
    heading: Option<u8>,
    list: Vec<Option<u64>>,
    counters: Vec<u64>,
    quote: usize,
    code: Option<String>,
    code_lang: String,
    bold: usize,
    italic: usize,
    strike: usize,
    link: Option<String>,
    image: usize,
    prefix: Option<String>,
    indent: f32,
}

impl State {
    fn new() -> Self {
        Self {
            runs: Vec::new(),
            heading: None,
            list: Vec::new(),
            counters: Vec::new(),
            quote: 0,
            code: None,
            code_lang: String::new(),
            bold: 0,
            italic: 0,
            strike: 0,
            link: None,
            image: 0,
            prefix: None,
            indent: 0.0,
        }
    }

    fn push(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if let Some(code) = &mut self.code {
            code.push_str(text);
            return;
        }
        self.runs.push(Run {
            text: text.to_string(),
            bold: self.bold > 0,
            italic: self.italic > 0,
            code: false,
            strike: self.strike > 0,
            link: self.link.clone(),
            image: self.image > 0,
        });
    }

    fn block_indent(&self) -> f32 {
        self.list.len().saturating_sub(1) as f32 * 18.0 + self.quote as f32 * 12.0
    }

    fn heading_size(level: u8) -> f32 {
        match level {
            1 => 30.0,
            2 => 24.0,
            3 => 19.5,
            4 => 17.0,
            5 => 15.5,
            _ => 14.8,
        }
    }
}

fn rich(run: &Run, size: f32, color: Color32, heading: bool) -> RichText {
    let mut t = RichText::new(run.text.as_str()).size(size).color(color);
    if run.code {
        t = t.code().size(size * 0.92);
    }
    if run.bold || heading {
        t = t.strong();
    }
    if run.italic {
        t = t.italics();
    }
    if run.strike {
        t = t.strikethrough();
    }
    t
}

fn text_span(ui: &mut Ui, text: &str, run: &Run, color: Color32, size: f32, heading: bool) {
    if text.is_empty() {
        return;
    }
    let mut r = run.clone();
    r.text = text.to_string();
    ui.add(egui::Label::new(rich(&r, size, color, heading)).wrap());
}

fn wikilink(
    ui: &mut Ui,
    inner: &str,
    run: &Run,
    graph: &Graph,
    source: &str,
    open: &mut Option<String>,
    size: f32,
    heading: bool,
) {
    let (dest, alias) = inner
        .split_once('|')
        .map(|(a, b)| (a.trim(), b.trim()))
        .unwrap_or((inner.trim(), ""));
    let dest_clean = dest.split('#').next().unwrap_or("").trim();
    let display = if !alias.is_empty() {
        alias.to_string()
    } else if dest_clean.is_empty() {
        dest.trim().trim_start_matches('#').to_string()
    } else if let Some((_, head)) = dest.split_once('#') {
        if head.trim().is_empty() {
            dest_clean.to_string()
        } else {
            format!("{dest_clean} > {}", head.trim())
        }
    } else {
        dest_clean.to_string()
    };
    if display.is_empty() {
        return;
    }
    let mut r = run.clone();
    r.text = display.clone();
    let resolved = !dest_clean.is_empty() && resolve_target(graph, source, dest_clean).is_some();
    let color = if resolved { ACCENT_BRIGHT } else { ACCENT };
    if dest_clean.is_empty() {
        text_span(ui, &display, run, color, size, heading);
        return;
    }
    let mut text = rich(&r, size, color, heading);
    if resolved {
        text = text.underline();
    }
    let resp = ui.link(text).on_hover_text(if resolved {
        format!("Open {dest_clean}")
    } else {
        format!("Create {dest_clean}")
    });
    if resp.clicked() {
        *open = Some(dest_clean.to_string());
    }
}

fn render_run(
    ui: &mut Ui,
    run: &Run,
    color: Color32,
    size: f32,
    heading: bool,
    graph: &Graph,
    source: &str,
    open: &mut Option<String>,
) {
    if run.image {
        let mut r = run.clone();
        r.text = format!("[image: {}]", run.text);
        r.code = false;
        text_span(ui, &r.text, &r, FAINT, size * 0.9, false);
        return;
    }
    if let Some(dest) = &run.link {
        let lower = dest.to_lowercase();
        let external = lower.starts_with("http://")
            || lower.starts_with("https://")
            || lower.starts_with("mailto:");
        if external {
            text_span(ui, &run.text, run, ACCENT, size, heading);
        } else {
            let resp = ui
                .link(rich(run, size, ACCENT_BRIGHT, heading))
                .on_hover_text(format!("Open {}", dest.trim()));
            if resp.clicked() {
                *open = Some(dest.trim().trim_start_matches("./").to_string());
            }
        }
        return;
    }
    if !run.text.contains("[[") {
        text_span(ui, &run.text, run, color, size, heading);
        return;
    }
    let mut rest = run.text.as_str();
    while let Some(start) = rest.find("[[") {
        let mut before = &rest[..start];
        if before.ends_with('!') {
            before = &before[..before.len() - 1];
        }
        text_span(ui, before, run, color, size, heading);
        let after = &rest[start + 2..];
        if let Some(end) = after.find("]]") {
            wikilink(ui, &after[..end], run, graph, source, open, size, heading);
            rest = &after[end + 2..];
        } else {
            text_span(ui, &rest[start..], run, color, size, heading);
            rest = "";
            break;
        }
    }
    text_span(ui, rest, run, color, size, heading);
}

/// pulldown-cmark splits unmatched brackets across text events (`[` + `[Note]]`),
/// so glue adjacent plain runs back together before looking for `[[wikilinks]]`.
fn merge_runs(raw: Vec<Run>) -> Vec<Run> {
    let mut out: Vec<Run> = Vec::with_capacity(raw.len());
    for run in raw {
        if let Some(last) = out.last_mut() {
            let mergeable = !run.code
                && !last.code
                && last.bold == run.bold
                && last.italic == run.italic
                && last.strike == run.strike
                && last.image == run.image
                && last.link == run.link;
            if mergeable {
                last.text.push_str(&run.text);
                continue;
            }
        }
        out.push(run);
    }
    out
}

fn flush(ui: &mut Ui, st: &mut State, graph: &Graph, source: &str, open: &mut Option<String>) {
    if st.runs.is_empty() && st.prefix.is_none() {
        st.heading = None;
        return;
    }
    let runs = merge_runs(std::mem::take(&mut st.runs));
    let prefix = st.prefix.take();
    let heading = st.heading.take();
    let level = heading.unwrap_or(0);
    let size = if level == 0 {
        14.8
    } else {
        State::heading_size(level)
    };
    let color = if level == 1 || level == 2 {
        ACCENT_BRIGHT
    } else {
        TEXT
    };
    let indent = st.indent;
    let bar = if st.quote > 0 {
        "| ".repeat(st.quote)
    } else {
        String::new()
    };
    let top = if level == 1 {
        14.0
    } else if level == 2 {
        10.0
    } else {
        5.0
    };

    ui.add_space(top);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.spacing_mut().item_spacing.y = 2.0;
        if indent > 0.0 {
            ui.add_space(indent);
        }
        if !bar.is_empty() {
            let c = if level > 0 && level <= 2 {
                ACCENT_DIM
            } else {
                DIM
            };
            ui.add(egui::Label::new(RichText::new(bar).color(c).size(size)));
        }
        if let Some(p) = prefix {
            let c = if p.starts_with("•") { ACCENT } else { DIM };
            ui.add(egui::Label::new(
                RichText::new(p).color(c).strong().size(size),
            ));
        }
        for run in &runs {
            render_run(ui, run, color, size, level > 0, graph, source, open);
        }
    });
    ui.add_space(if heading.is_some() { 6.0 } else { 7.0 });
}

fn render_code(ui: &mut Ui, lang: &str, code: &str) {
    ui.add_space(6.0);
    let shown = code.strip_suffix('\n').unwrap_or(code);
    Frame::new()
        .fill(CODE_BG)
        .stroke(egui::Stroke::new(1.0, LINE))
        .corner_radius(7)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !lang.is_empty() {
                ui.label(RichText::new(lang).color(FAINT).size(11.0).monospace());
            }
            ui.add(
                egui::Label::new(
                    RichText::new(shown)
                        .color(ACCENT_BRIGHT)
                        .monospace()
                        .size(13.0),
                )
                .wrap(),
            );
        });
    ui.add_space(8.0);
}

/// Render the Markdown document inside a scroll area. Returns a link target if clicked.
pub fn preview_ui(
    ui: &mut Ui,
    content: &str,
    graph: &Graph,
    source: &str,
    id_salt: impl std::hash::Hash + std::fmt::Debug,
) -> Option<String> {
    let mut open: Option<String> = None;
    ScrollArea::vertical()
        .id_salt(id_salt)
        .auto_shrink([false; 2])
        .show(ui, |ui| {
            theme::content_column(ui, 860.0, |ui| {
                if content.trim().is_empty() {
                    ui.add_space(24.0);
                    ui.label(RichText::new("This note is empty.").color(DIM).italics());
                    ui.add_space(6.0);
                    ui.label(
                        RichText::new("Press Ctrl+E to edit, or type in Edit mode.")
                            .color(FAINT)
                            .size(12.0),
                    );
                }
                let mut opts = Options::empty();
                opts.insert(Options::ENABLE_STRIKETHROUGH);
                opts.insert(Options::ENABLE_TASKLISTS);
                let parser = Parser::new_ext(content, opts);
                let mut st = State::new();
                for event in parser {
                    match event {
                        Event::Start(tag) => match tag {
                            Tag::Paragraph => {
                                if !st.runs.is_empty() {
                                    flush(ui, &mut st, graph, source, &mut open);
                                }
                                st.heading = None;
                                if st.prefix.is_none() {
                                    st.indent = st.block_indent();
                                }
                            }
                            Tag::Heading { level, .. } => {
                                if !st.runs.is_empty() {
                                    flush(ui, &mut st, graph, source, &mut open);
                                }
                                st.prefix = None;
                                st.heading = Some(match level {
                                    HeadingLevel::H1 => 1,
                                    HeadingLevel::H2 => 2,
                                    HeadingLevel::H3 => 3,
                                    HeadingLevel::H4 => 4,
                                    HeadingLevel::H5 => 5,
                                    HeadingLevel::H6 => 6,
                                });
                                st.indent = st.block_indent();
                            }
                            Tag::BlockQuote(_) => {
                                flush(ui, &mut st, graph, source, &mut open);
                                st.quote += 1;
                            }
                            Tag::CodeBlock(kind) => {
                                flush(ui, &mut st, graph, source, &mut open);
                                st.code_lang = match kind {
                                    CodeBlockKind::Fenced(l) => l.trim().to_string(),
                                    CodeBlockKind::Indented => String::new(),
                                };
                                st.code = Some(String::new());
                            }
                            Tag::List(start) => {
                                flush(ui, &mut st, graph, source, &mut open);
                                st.list.push(start);
                                st.counters.push(start.unwrap_or(1).saturating_sub(1));
                            }
                            Tag::Item => {
                                flush(ui, &mut st, graph, source, &mut open);
                                st.indent = st.block_indent();
                                if let Some(counter) = st.counters.last_mut() {
                                    *counter += 1;
                                    let ordered = st.list.last().copied().flatten().is_some();
                                    st.prefix = Some(if ordered {
                                        format!("{counter}. ")
                                    } else {
                                        "• ".to_string()
                                    });
                                } else {
                                    st.prefix = Some("• ".to_string());
                                }
                            }
                            Tag::Emphasis => st.italic += 1,
                            Tag::Strong => st.bold += 1,
                            Tag::Strikethrough => st.strike += 1,
                            Tag::Link { dest_url, .. } => st.link = Some(dest_url.to_string()),
                            Tag::Image { .. } => st.image += 1,
                            _ => {}
                        },
                        Event::End(tag) => match tag {
                            TagEnd::Paragraph | TagEnd::Heading(_) => {
                                flush(ui, &mut st, graph, source, &mut open)
                            }
                            TagEnd::BlockQuote(_) => {
                                flush(ui, &mut st, graph, source, &mut open);
                                st.quote = st.quote.saturating_sub(1);
                            }
                            TagEnd::CodeBlock => {
                                if let Some(code) = st.code.take() {
                                    render_code(ui, &st.code_lang, &code);
                                }
                                st.code_lang.clear();
                            }
                            TagEnd::List(_) => {
                                flush(ui, &mut st, graph, source, &mut open);
                                st.list.pop();
                                st.counters.pop();
                            }
                            TagEnd::Item => flush(ui, &mut st, graph, source, &mut open),
                            TagEnd::Emphasis => st.italic = st.italic.saturating_sub(1),
                            TagEnd::Strong => st.bold = st.bold.saturating_sub(1),
                            TagEnd::Strikethrough => st.strike = st.strike.saturating_sub(1),
                            TagEnd::Link => st.link = None,
                            TagEnd::Image => st.image = st.image.saturating_sub(1),
                            _ => {}
                        },
                        Event::Text(t) => st.push(&t),
                        Event::Code(c) => st.runs.push(Run {
                            text: c.to_string(),
                            code: true,
                            bold: st.bold > 0,
                            italic: st.italic > 0,
                            strike: st.strike > 0,
                            link: st.link.clone(),
                            image: st.image > 0,
                        }),
                        Event::SoftBreak => st.push(" "),
                        Event::HardBreak => st.push("\n"),
                        Event::Rule => {
                            flush(ui, &mut st, graph, source, &mut open);
                            ui.add_space(8.0);
                            ui.separator();
                            ui.add_space(8.0);
                        }
                        Event::TaskListMarker(done) => {
                            st.runs.push(Run {
                                text: if done { "[x] " } else { "[ ] " }.to_string(),
                                bold: true,
                                ..Default::default()
                            });
                        }
                        Event::Html(h) => {
                            st.push(h.trim());
                        }
                        _ => {}
                    }
                }
                flush(ui, &mut st, graph, source, &mut open);

                // Backlinks keep the "linked thought" loop visible while reading.
                ui.add_space(34.0);
                ui.separator();
                ui.add_space(10.0);
                let links = backlinks(graph, source);
                ui.label(
                    RichText::new(format!("BACKLINKS  {}", links.len()))
                        .color(ACCENT_DIM)
                        .size(11.5)
                        .strong(),
                );
                ui.add_space(4.0);
                if links.is_empty() {
                    ui.label(
                        RichText::new("No notes link here yet. Mention this note as [[title]].")
                            .color(FAINT)
                            .size(12.5),
                    );
                } else {
                    for path in links {
                        let title = title_for(graph, path);
                        let resp = ui.add(
                            egui::Button::new(RichText::new(title).color(ACCENT_BRIGHT))
                                .frame(false)
                                .min_size(egui::vec2(0.0, 24.0)),
                        );
                        let resp = resp.on_hover_text(path);
                        if resp.clicked() {
                            open = Some(path.to_string());
                        }
                    }
                }
                ui.add_space(40.0);
            });
        });
    open
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn brackets_merge_into_one_run() {
        let mk = |t: &str| Run {
            text: t.to_string(),
            ..Default::default()
        };
        let runs = merge_runs(vec![mk("- "), mk("["), mk("[Note]]"), mk(" tail")]);
        assert_eq!(runs.len(), 1);
        assert_eq!(runs[0].text, "- [[Note]] tail");
    }

    #[test]
    fn code_stays_separate() {
        let plain = |t: &str| Run {
            text: t.to_string(),
            ..Default::default()
        };
        let code = |t: &str| Run {
            text: t.to_string(),
            code: true,
            ..Default::default()
        };
        let runs = merge_runs(vec![plain("a"), code("b"), plain("c")]);
        assert_eq!(runs.len(), 3);
    }
}
