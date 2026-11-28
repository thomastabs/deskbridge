//! The Help tab: renders `docs/HELP.md`, which ships inside the exe, so the
//! in-app guide and the one on GitHub are the same text.
//!
//! Only the bits of Markdown the guide uses are supported: `#` and `##`
//! headings, `-` bullets, `1.` steps, `**bold**` and `` `code` ``.

use eframe::egui::{self, text::LayoutJob, FontId, TextFormat};

use super::App;
use crate::i18n::tr;

pub const HELP_MD: &str = include_str!("../../docs/HELP.md");
pub const HELP_PT_MD: &str = include_str!("../../docs/HELP.pt.md");

/// The guide in the interface language.
fn guide() -> (&'static str, &'static str) {
    if crate::i18n::is_portuguese() {
        (HELP_PT_MD, "HELP.pt.md")
    } else {
        (HELP_MD, "HELP.md")
    }
}

/// One `##` section of the guide.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub title: String,
    pub lines: Vec<String>,
}

/// Splits the guide into an intro (before the first `##`) and sections.
/// Wrapped lines are joined back into one line per paragraph or bullet.
pub fn parse(md: &str) -> (Vec<String>, Vec<Section>) {
    let mut intro = Vec::new();
    let mut sections: Vec<Section> = Vec::new();
    let mut current: Option<Section> = None;
    let mut para = String::new();

    fn flush(para: &mut String, out: &mut Vec<String>) {
        if !para.trim().is_empty() {
            out.push(para.trim().to_string());
        }
        para.clear();
    }

    for raw in md.lines() {
        let line = raw.trim_end();
        let target = match current.as_mut() {
            Some(s) => &mut s.lines,
            None => &mut intro,
        };
        if line.starts_with("# ") {
            continue; // document title; the tab shows its own
        } else if let Some(title) = line.strip_prefix("## ") {
            flush(&mut para, target);
            if let Some(s) = current.take() {
                sections.push(s);
            }
            current = Some(Section {
                title: title.trim().to_string(),
                lines: Vec::new(),
            });
        } else if line.trim().is_empty() {
            flush(&mut para, target);
        } else if is_item(line.trim_start()) {
            flush(&mut para, target);
            para.push_str(line.trim());
        } else {
            if !para.is_empty() {
                para.push(' ');
            }
            para.push_str(line.trim());
        }
    }
    let target = match current.as_mut() {
        Some(s) => &mut s.lines,
        None => &mut intro,
    };
    flush(&mut para, target);
    if let Some(s) = current {
        sections.push(s);
    }
    (intro, sections)
}

/// `- item` or `12. step`
fn is_item(line: &str) -> bool {
    line.starts_with("- ")
        || line
            .split_once(". ")
            .is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()))
}

/// Lays out `**bold**` and `` `code` `` within one line.
fn inline(ui: &egui::Ui, text: &str) -> LayoutJob {
    let style = ui.style();
    let body = FontId::proportional(14.0);
    let mono = FontId::monospace(13.0);
    let normal = style.visuals.text_color();
    let strong = style.visuals.strong_text_color();
    let mut job = LayoutJob::default();
    job.wrap.max_width = ui.available_width();
    let (mut bold, mut code) = (false, false);
    let mut buf = String::new();
    let push = |job: &mut LayoutJob, buf: &mut String, bold: bool, code: bool| {
        if buf.is_empty() {
            return;
        }
        let format = if code {
            TextFormat {
                font_id: mono.clone(),
                color: strong,
                background: style.visuals.code_bg_color,
                ..Default::default()
            }
        } else {
            TextFormat {
                font_id: body.clone(),
                color: if bold { strong } else { normal },
                ..Default::default()
            }
        };
        job.append(buf, 0.0, format);
        buf.clear();
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '`' {
            push(&mut job, &mut buf, bold, code);
            code = !code;
        } else if !code && c == '*' && chars.peek() == Some(&'*') {
            chars.next();
            push(&mut job, &mut buf, bold, code);
            bold = !bold;
        } else {
            buf.push(c);
        }
    }
    push(&mut job, &mut buf, bold, code);
    job
}

fn render_line(ui: &mut egui::Ui, line: &str) {
    if let Some(rest) = line.strip_prefix("- ") {
        ui.horizontal_wrapped(|ui| {
            ui.label("  -");
            let job = inline(ui, rest);
            ui.label(job);
        });
    } else if is_item(line) {
        let (n, rest) = line.split_once(". ").unwrap_or(("", line));
        ui.horizontal_wrapped(|ui| {
            ui.label(egui::RichText::new(format!("  {n}.")).strong());
            let job = inline(ui, rest);
            ui.label(job);
        });
    } else {
        let job = inline(ui, line);
        ui.label(job);
    }
    ui.add_space(2.0);
}

impl App {
    pub(super) fn help_ui(&mut self, ui: &mut egui::Ui) {
        let (md, file) = guide();
        let (intro, sections) = parse(md);
        ui.horizontal(|ui| {
            ui.heading(tr("How to use DeskBridge"));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.hyperlink_to(
                    tr("Open on GitHub"),
                    format!("https://github.com/thomastabs/deskbridge/blob/main/docs/{file}"),
                );
            });
        });
        ui.horizontal(|ui| {
            ui.label(tr("Search:"));
            ui.add(
                egui::TextEdit::singleline(&mut self.help_filter)
                    .hint_text(tr("e.g. firewall, monitor, files"))
                    .desired_width(240.0),
            );
            if !self.help_filter.is_empty() && ui.button(tr("Clear")).clicked() {
                self.help_filter.clear();
            }
        });
        ui.separator();

        let filter = self.help_filter.trim().to_lowercase();
        egui::ScrollArea::vertical().show(ui, |ui| {
            if filter.is_empty() {
                for line in &intro {
                    render_line(ui, line);
                }
                ui.add_space(6.0);
            }
            let mut shown = 0;
            for (i, section) in sections.iter().enumerate() {
                let whole = filter.is_empty() || section.title.to_lowercase().contains(&filter);
                let matches: Vec<&String> = if whole {
                    section.lines.iter().collect()
                } else {
                    section
                        .lines
                        .iter()
                        .filter(|l| l.to_lowercase().contains(&filter))
                        .collect()
                };
                if matches.is_empty() {
                    continue;
                }
                shown += 1;
                egui::CollapsingHeader::new(
                    egui::RichText::new(&section.title).strong().size(16.0),
                )
                .id_salt(("help", i))
                // Quick start open by default; everything open while searching.
                .default_open(i == 0)
                .open(if filter.is_empty() { None } else { Some(true) })
                .show(ui, |ui| {
                    for line in matches {
                        render_line(ui, line);
                    }
                });
            }
            if shown == 0 {
                ui.weak(tr("Nothing in the guide matches that."));
            }
            ui.add_space(8.0);
            ui.weak(tr(
                "Still stuck? The Log tab shows what DeskBridge did and any errors. Issues: \
                 github.com/thomastabs/deskbridge/issues",
            ));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bundled_guide_parses_into_sections() {
        let (intro, sections) = parse(HELP_MD);
        assert!(!intro.is_empty());
        let titles: Vec<&str> = sections.iter().map(|s| s.title.as_str()).collect();
        assert_eq!(titles.first(), Some(&"Quick start"));
        assert!(titles.contains(&"Troubleshooting"));
        assert!(
            sections.iter().all(|s| !s.lines.is_empty()),
            "no empty sections"
        );
    }

    #[test]
    fn the_portuguese_guide_has_the_same_sections() {
        let (_, en) = parse(HELP_MD);
        let (intro, pt) = parse(HELP_PT_MD);
        assert!(!intro.is_empty());
        assert_eq!(en.len(), pt.len());
        assert_eq!(pt[0].title, "Início rápido");
        assert!(pt.iter().all(|s| !s.lines.is_empty()));
    }

    #[test]
    fn wrapped_lines_join_and_items_split() {
        let md = "## A\n- one\n  continues\n- two\n\n1. step\n2. next\nplain text\nwrapped\n";
        let (_, s) = parse(md);
        assert_eq!(
            s[0].lines,
            vec![
                "- one continues",
                "- two",
                "1. step",
                "2. next plain text wrapped"
            ]
        );
    }

    #[test]
    fn numbered_items_are_recognised() {
        assert!(is_item("1. Run it"));
        assert!(is_item("- bullet"));
        assert!(!is_item("Version 0.4. Done"));
    }
}
