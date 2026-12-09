//! B6: the commit-row actions that run outside the core's operation machine:
//! reset --hard (behind an explicit confirmation), checkout of a commit
//! (detached HEAD), and the read-only "compare with HEAD" view. A child of
//! `history_view`. Every write goes through `shell::quick`, which checks that
//! `HEAD` is still what this view showed.

use gpui::{
    AnchoredPositionMode, AnyElement, KeyDownEvent, MouseButton, StatefulInteractiveElement, point,
};
use shell::quick::{QuickOps, StashPreview};
use tokens::{DIALOG, RADIUS_LG, Rgba, SPACE_4, SPACE_6, TEXT_TITLE};
use ui::convert::shadows;

use super::*;
use crate::branch_panel::ops::{DiffLine, classify_diff_line};

/// Most diff lines the comparison draws.
const COMPARE_LINES: usize = 1500;

/// The comparison while it loads, once read, or when it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CompareState {
    Loading,
    Ready(StashPreview),
    Failed(String),
}

/// The dialog over the History page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Modal {
    /// "Are you sure": reset --hard to this commit.
    ConfirmHard(Oid),
    Busy(String),
    Outcome {
        text: String,
        error: bool,
    },
    Compare {
        oid: Oid,
        state: CompareState,
    },
}

/// The warning shown before a hard reset.
pub fn hard_reset_text(branch: &str, short: &str) -> String {
    format!(
        "Reset {branch} hard to {short}? Every uncommitted change in the working tree and the \
         index is permanently discarded, and commits after {short} leave {branch}. This cannot \
         be undone with Ctrl+Z."
    )
}

impl HistoryPane {
    fn head_now(&self, cx: &Context<Self>) -> Option<Head> {
        self.session
            .read(cx)
            .state
            .snapshot
            .disk()
            .map(|disk| disk.head.clone())
    }

    fn core_busy(&self, cx: &Context<Self>) -> bool {
        self.session.read(cx).state.ops.running.is_some()
    }

    fn outcome(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.modal = Some(Modal::Outcome {
            text: text.into(),
            error,
        });
        cx.notify();
    }

    pub(super) fn close_modal(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.modal, Some(Modal::Busy(_))) {
            self.modal = None;
            cx.notify();
        }
    }

    pub(super) fn ask_hard_reset(&mut self, oid: Oid, cx: &mut Context<Self>) {
        self.row_menu = None;
        self.modal = Some(Modal::ConfirmHard(oid));
        cx.notify();
    }

    /// Runs a guarded write off the UI thread; the watcher then triggers the
    /// fresh read that updates everything else.
    fn run_write(
        &mut self,
        busy: &str,
        done_text: String,
        job: impl FnOnce(QuickOps, Head) -> Result<(), String> + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let Some(head) = self.head_now(cx) else {
            return;
        };
        if self.core_busy(cx) {
            self.outcome(
                "Another operation is running. Try again when it finishes.",
                true,
                cx,
            );
            return;
        }
        self.row_menu = None;
        self.modal = Some(Modal::Busy(busy.to_owned()));
        cx.notify();
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { job(ops, head) })
                .await;
            this.update(cx, |this, cx| match result {
                Ok(()) => this.outcome(done_text, false, cx),
                Err(error) => this.outcome(error, true, cx),
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn confirm_hard_reset(&mut self, oid: Oid, cx: &mut Context<Self>) {
        let short = ui::short_hash(oid.as_hex()).to_owned();
        self.run_write(
            "Resetting the working tree…",
            format!("Reset hard to {short}."),
            move |ops, head| ops.reset_hard(&head, &oid),
            cx,
        );
    }

    pub(super) fn checkout_detached(&mut self, oid: Oid, cx: &mut Context<Self>) {
        let short = ui::short_hash(oid.as_hex()).to_owned();
        self.run_write(
            "Checking out the commit…",
            format!("HEAD is detached at {short}."),
            move |ops, head| ops.checkout_detached(&head, &oid),
            cx,
        );
    }

    pub(super) fn open_compare(&mut self, oid: Oid, cx: &mut Context<Self>) {
        self.row_menu = None;
        self.modal = Some(Modal::Compare {
            oid: oid.clone(),
            state: CompareState::Loading,
        });
        cx.notify();
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let read = oid.clone();
            let result = cx
                .background_executor()
                .spawn(async move { ops.compare_with_head(&read) })
                .await;
            this.update(cx, |this, cx| {
                if let Some(Modal::Compare { oid: open, state }) = &mut this.modal
                    && *open == oid
                {
                    *state = match result {
                        Ok(preview) => CompareState::Ready(preview),
                        Err(error) => CompareState::Failed(error),
                    };
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    pub(super) fn render_modal(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let modal = self.modal.clone()?;
        let p = cx.palette();
        let text = |s: String, color: tokens::Rgba| {
            div()
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(color))
                .child(s)
        };
        let col = || div().flex().flex_col().gap(px(SPACE_2));
        let row = || div().flex().flex_wrap().gap(px(SPACE_2));
        let close_ent = cx.entity();
        let close_button = |ent: Entity<Self>, label: &'static str| {
            Button::new("history-modal-close-btn", label)
                .on_click(move |_, _, cx| ent.update(cx, |pane, cx| pane.close_modal(cx)))
        };
        let (title, body, width) = match modal {
            Modal::ConfirmHard(oid) => {
                let branch = match self.head_now(cx) {
                    Some(Head::Branch { name, .. }) => name.0,
                    _ => "the current commit".to_owned(),
                };
                let short = ui::short_hash(oid.as_hex()).to_owned();
                let go = cx.entity();
                (
                    "Reset hard",
                    col()
                        .child(text(hard_reset_text(&branch, &short), p.danger))
                        .child(
                            row()
                                .child(
                                    Button::new("history-reset-hard-go", "Reset hard")
                                        .danger()
                                        .on_click(move |_, _, cx| {
                                            let oid = oid.clone();
                                            go.update(cx, |pane, cx| {
                                                pane.confirm_hard_reset(oid, cx)
                                            })
                                        }),
                                )
                                .child(close_button(close_ent.clone(), "Cancel")),
                        ),
                    DIALOG,
                )
            }
            Modal::Busy(what) => ("Working", col().child(text(what, p.ink_muted)), DIALOG),
            Modal::Outcome {
                text: message,
                error,
            } => (
                if error { "Could not finish" } else { "Done" },
                col()
                    .child(
                        div()
                            .max_h(px(240.))
                            .overflow_hidden()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(if error { p.danger } else { p.ink }))
                            .child(message),
                    )
                    .child(row().child(close_button(close_ent.clone(), "Close"))),
                DIALOG,
            ),
            Modal::Compare { oid, state } => {
                let short = ui::short_hash(oid.as_hex()).to_owned();
                let mut body = col().child(text(
                    format!("What changes going from {short} to HEAD"),
                    p.ink_muted,
                ));
                match &state {
                    CompareState::Loading => {
                        body = body.child(text("Reading the difference…".into(), p.ink_faint))
                    }
                    CompareState::Failed(error) => body = body.child(text(error.clone(), p.danger)),
                    CompareState::Ready(preview) if preview.files.is_empty() => {
                        body = body.child(text(format!("{short} and HEAD are identical."), p.ink))
                    }
                    CompareState::Ready(preview) => {
                        body = body.child(text(
                            format!("{} changed file(s)", preview.files.len()),
                            p.ink_muted,
                        ));
                        let files = preview.files.iter().fold(col(), |files, (status, path)| {
                            files.child(
                                div()
                                    .flex()
                                    .gap(px(SPACE_2))
                                    .text_style(&TEXT_CODE_SMALL, cx)
                                    .text_color(hsla(p.ink))
                                    .child(div().w(px(SPACE_4)).child(status.clone()))
                                    .child(div().truncate().child(path.clone())),
                            )
                        });
                        let mut diff = div().flex().flex_col();
                        for line in preview.diff.lines().take(COMPARE_LINES) {
                            let (bg, ink) = match classify_diff_line(line) {
                                DiffLine::Added => (Some(p.add_bg), p.ink),
                                DiffLine::Removed => (Some(p.remove_bg), p.ink),
                                DiffLine::Hunk => (None, p.accent),
                                DiffLine::Header => (None, p.ink_muted),
                                DiffLine::Context => (None, p.ink),
                            };
                            let mut el = div()
                                .px(px(SPACE_1))
                                .text_style(&TEXT_CODE_SMALL, cx)
                                .text_color(hsla(ink))
                                .child(if line.is_empty() {
                                    " ".to_owned()
                                } else {
                                    line.to_owned()
                                });
                            if let Some(bg) = bg {
                                el = el.bg(hsla(bg));
                            }
                            diff = diff.child(el);
                        }
                        if preview.truncated || preview.diff.lines().count() > COMPARE_LINES {
                            diff = diff.child(text("The diff is cut here.".into(), p.ink_faint));
                        }
                        body = body
                            .child(
                                div()
                                    .id("compare-files")
                                    .max_h(px(96.))
                                    .overflow_y_scroll()
                                    .child(files),
                            )
                            .child(
                                div()
                                    .id("compare-diff")
                                    .max_h(px(360.))
                                    .overflow_y_scroll()
                                    .rounded(px(RADIUS_SM))
                                    .border_1()
                                    .border_color(hsla(p.line))
                                    .child(diff),
                            );
                    }
                }
                (
                    "Compare with HEAD",
                    body.child(row().child(close_button(close_ent.clone(), "Close"))),
                    DIALOG * 1.6,
                )
            }
        };
        let (backdrop_close, header_close, key_close) = (cx.entity(), cx.entity(), cx.entity());
        let viewport = window.viewport_size();
        Some(
            deferred(
                anchored()
                    .position_mode(AnchoredPositionMode::Window)
                    .position(point(px(0.), px(0.)))
                    .child(
                        div()
                            .id("history-modal-backdrop")
                            .w(viewport.width)
                            .h(viewport.height)
                            .flex()
                            .items_center()
                            .justify_center()
                            .p(px(SPACE_6))
                            .bg(hsla(Rgba::new(0, 0, 0, 0.45)))
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                backdrop_close.update(cx, |pane, cx| pane.close_modal(cx));
                            })
                            .child(
                                div()
                                    .id("history-modal-dialog")
                                    .occlude()
                                    .flex()
                                    .flex_col()
                                    .w(px(width))
                                    .max_w(gpui::relative(0.95))
                                    .gap(px(SPACE_4))
                                    .p(px(SPACE_6))
                                    .rounded(px(RADIUS_LG))
                                    .bg(hsla(p.bg_panel))
                                    .border_1()
                                    .border_color(hsla(p.line))
                                    .shadow(shadows(p.shadow_overlay))
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                                        if event.keystroke.key == "escape" {
                                            cx.stop_propagation();
                                            key_close.update(cx, |pane, cx| pane.close_modal(cx));
                                        }
                                    })
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(px(SPACE_2))
                                            .child(
                                                div()
                                                    .text_style(&TEXT_TITLE, cx)
                                                    .text_color(hsla(p.ink))
                                                    .child(title),
                                            )
                                            .child(
                                                Button::new("history-modal-close", "")
                                                    .tooltip("Close dialog")
                                                    .icon(IconName::Close)
                                                    .ghost()
                                                    .compact()
                                                    .on_click(move |_, _, cx| {
                                                        header_close.update(cx, |pane, cx| {
                                                            pane.close_modal(cx)
                                                        });
                                                    }),
                                            ),
                                    )
                                    .child(body),
                            ),
                    ),
            )
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hard_reset_warning_names_the_branch_and_the_loss() {
        let text = hard_reset_text("main", "abc1234");
        assert!(text.contains("main") && text.contains("abc1234"));
        assert!(text.contains("permanently discarded"));
        assert!(text.contains("cannot be undone"));
    }
}
