//! Read-only Git Activity drawer (B4): the recent git commands the app ran,
//! with status, duration and their stdout/stderr. It renders the shell's
//! activity log and sends nothing back to git; it is not a terminal.

use std::collections::HashSet;
use std::time::Duration;

use gpui::{
    ClipboardItem, Context, ElementId, InteractiveElement, IntoElement, ParentElement, Render,
    StatefulInteractiveElement, Styled, Task, Window, div, px,
};
use shell::activity::{ActivityFilter, ActivityStatus, GitActivityEntry, recorder};
use tokens::{FontFamily, ROW_LIST, SPACE_1, SPACE_2, SPACE_3, TEXT_CODE_SMALL, TEXT_SMALL};
use ui::convert::hsla;
use ui::{Button, Icon, IconName, Pill, PillTone, Segmented, TextStyleExt, ThemeExt};

/// How often an open drawer checks the recorder for new activity.
const POLL: Duration = Duration::from_millis(300);
/// Drawer body height, in list rows.
const DRAWER_ROWS: f32 = 9.0;

pub struct ActivityView {
    open: bool,
    filter: ActivityFilter,
    expanded: HashSet<u64>,
    seen_revision: u64,
    _poll: Option<Task<()>>,
}

impl ActivityView {
    pub fn new() -> Self {
        Self {
            open: false,
            filter: ActivityFilter::All,
            expanded: HashSet::new(),
            seen_revision: recorder().revision(),
            _poll: None,
        }
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        self.open = !self.open;
        self._poll = if self.open {
            self.seen_revision = recorder().revision();
            Some(cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(POLL).await;
                    let alive = this.update(cx, |view, cx| {
                        let revision = recorder().revision();
                        if revision != view.seen_revision {
                            view.seen_revision = revision;
                            cx.notify();
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            }))
        } else {
            None
        };
        cx.notify();
    }

    fn toggle_entry(&mut self, id: u64, cx: &mut Context<Self>) {
        if !self.expanded.remove(&id) {
            self.expanded.insert(id);
        }
        cx.notify();
    }

    fn copy_output(&self, cx: &mut Context<Self>) {
        let entries = recorder().snapshot(self.filter);
        cx.write_to_clipboard(ClipboardItem::new_string(copy_text(&entries)));
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        recorder().clear();
        self.expanded.clear();
        cx.notify();
    }

    fn render_entry(&self, entry: &GitActivityEntry, cx: &mut Context<Self>) -> gpui::AnyElement {
        let p = cx.palette();
        let id = entry.id;
        let open = self.expanded.contains(&id);
        let (label, tone) = match entry.status {
            ActivityStatus::Running => ("Running", PillTone::Accent),
            ActivityStatus::Ok => ("OK", PillTone::Success),
            ActivityStatus::Failed => ("Failed", PillTone::Danger),
            ActivityStatus::Cancelled => ("Cancelled", PillTone::Warning),
        };
        let mono = cx.ui_theme().family(FontFamily::Mono);
        let mut row = div()
            .flex()
            .flex_col()
            .border_b_1()
            .border_color(hsla(p.line))
            .child(
                div()
                    .id(ElementId::NamedInteger("activity-row".into(), id))
                    .flex()
                    .items_center()
                    .gap(px(SPACE_2))
                    .h(px(ROW_LIST))
                    .px(px(SPACE_3))
                    .cursor_pointer()
                    .hover(|s| s.bg(hsla(p.bg_hover)))
                    .on_click(cx.listener(move |this, _, _, cx| this.toggle_entry(id, cx)))
                    .child(
                        Icon::new(if open {
                            IconName::ChevronDown
                        } else {
                            IconName::ChevronRight
                        })
                        .color(p.ink_muted),
                    )
                    .child(Pill::new(label).tone(tone).compact())
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .font_family(mono.clone())
                            .text_style(&TEXT_CODE_SMALL, cx)
                            .child(entry.command_line()),
                    )
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(duration_label(entry)),
                    ),
            );
        if open {
            row = row.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_1))
                    .px(px(SPACE_3))
                    .pb(px(SPACE_2))
                    .bg(hsla(p.bg_app))
                    .text_style(&TEXT_CODE_SMALL, cx)
                    .font_family(mono)
                    .child(output_block("stdout", &entry.stdout, entry, cx))
                    .child(output_block("stderr", &entry.stderr, entry, cx)),
            );
        }
        row.into_any_element()
    }
}

fn output_block(
    name: &str,
    text: &str,
    entry: &GitActivityEntry,
    cx: &mut Context<ActivityView>,
) -> gpui::AnyElement {
    let p = cx.palette();
    let body = if text.trim().is_empty() {
        match entry.status {
            ActivityStatus::Running => "(running…)".to_owned(),
            _ => "(empty)".to_owned(),
        }
    } else {
        text.trim_end().to_owned()
    };
    let failed_stderr = name == "stderr" && entry.status == ActivityStatus::Failed;
    div()
        .flex()
        .flex_col()
        .child(
            div()
                .text_color(hsla(p.ink_faint))
                .child(match entry.exit_code {
                    Some(code) if name == "stderr" => format!("{name} · exit {code}"),
                    _ => name.to_owned(),
                }),
        )
        .child(
            div()
                .text_color(hsla(if failed_stderr { p.danger } else { p.ink }))
                .child(body),
        )
        .into_any_element()
}

fn duration_label(entry: &GitActivityEntry) -> String {
    match entry.duration_ms {
        Some(ms) => format_duration(ms),
        None => "…".to_owned(),
    }
}

/// `850 ms`, `1.2 s`, `2m 05s`.
pub fn format_duration(ms: u64) -> String {
    if ms < 1000 {
        format!("{ms} ms")
    } else if ms < 60_000 {
        format!("{:.1} s", ms as f64 / 1000.0)
    } else {
        let secs = ms / 1000;
        format!("{}m {:02}s", secs / 60, secs % 60)
    }
}

/// Plain text of `entries` for the clipboard, newest first.
pub fn copy_text(entries: &[GitActivityEntry]) -> String {
    let mut out = String::new();
    for entry in entries.iter().rev() {
        out.push_str("$ ");
        out.push_str(&entry.command_line());
        if let Some(code) = entry.exit_code {
            out.push_str(&format!("  (exit {code})"));
        }
        out.push('\n');
        for text in [&entry.stdout, &entry.stderr] {
            if !text.trim().is_empty() {
                out.push_str(text.trim_end());
                out.push('\n');
            }
        }
        out.push('\n');
    }
    out
}

impl Render for ActivityView {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let entries = recorder().snapshot(self.filter);
        let failures = recorder().snapshot(ActivityFilter::ErrorsOnly).len();
        let view = cx.entity();

        let bar_label = if failures > 0 {
            format!("Git Activity · {failures} failed")
        } else {
            "Git Activity".to_owned()
        };
        let bar = div()
            .flex()
            .items_center()
            .h(px(ROW_LIST))
            .px(px(SPACE_2))
            .bg(hsla(p.bg_panel))
            .border_t_1()
            .border_color(hsla(p.line))
            .child(
                Button::new("activity-toggle", bar_label)
                    .icon(IconName::Lines)
                    .ghost()
                    .compact()
                    .tooltip("Toggle Git Activity Log")
                    .on_click(cx.listener(|this, _, _, cx| this.toggle(cx))),
            );

        let mut root = div().flex().flex_col().flex_none();
        if self.open {
            let filter_index = usize::from(self.filter == ActivityFilter::ErrorsOnly);
            let select = view;
            let header = div()
                .flex()
                .items_center()
                .gap(px(SPACE_2))
                .h(px(ROW_LIST))
                .px(px(SPACE_3))
                .border_t_1()
                .border_color(hsla(p.line))
                .bg(hsla(p.bg_panel))
                .child(
                    div()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_muted))
                        .child("Recent git commands (read-only)"),
                )
                .child(div().flex_1())
                .child(Segmented::new(
                    "activity-filter",
                    vec!["All".into(), "Errors".into()],
                    filter_index,
                    move |index, _, cx| {
                        select.update(cx, |this, cx| {
                            this.filter = if index == 1 {
                                ActivityFilter::ErrorsOnly
                            } else {
                                ActivityFilter::All
                            };
                            cx.notify();
                        });
                    },
                ))
                .child(
                    Button::new("activity-copy", "Copy output")
                        .icon(IconName::Copy)
                        .compact()
                        .disabled(entries.is_empty())
                        .on_click(cx.listener(|this, _, _, cx| this.copy_output(cx))),
                )
                .child(
                    Button::new("activity-clear", "Clear")
                        .icon(IconName::Trash)
                        .compact()
                        .on_click(cx.listener(|this, _, _, cx| this.clear(cx))),
                );

            let mut list = div()
                .id("activity-list")
                .flex()
                .flex_col()
                .h(px(ROW_LIST * DRAWER_ROWS))
                .overflow_y_scroll()
                .bg(hsla(p.bg_panel));
            if entries.is_empty() {
                list = list.child(
                    div()
                        .p(px(SPACE_3))
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_faint))
                        .child("No git activity yet."),
                );
            }
            for entry in entries.iter().rev() {
                list = list.child(self.render_entry(entry, cx));
            }
            root = root.child(header).child(list);
        }
        root.child(bar)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(status: ActivityStatus, code: Option<i32>) -> GitActivityEntry {
        GitActivityEntry {
            id: 1,
            repo_root: None,
            args: vec!["push".into(), "origin".into()],
            status,
            exit_code: code,
            duration_ms: Some(10),
            stdout: "out\n".into(),
            stderr: "hook failed\n".into(),
            started_at_secs: 0,
        }
    }

    #[test]
    fn durations_read_naturally() {
        assert_eq!(format_duration(850), "850 ms");
        assert_eq!(format_duration(1200), "1.2 s");
        assert_eq!(format_duration(125_000), "2m 05s");
    }

    #[test]
    fn copy_text_has_command_exit_and_both_streams() {
        let text = copy_text(&[entry(ActivityStatus::Failed, Some(1))]);
        assert!(text.starts_with("$ git push origin  (exit 1)\n"));
        assert!(text.contains("out\n"));
        assert!(text.contains("hook failed\n"));
    }
}
