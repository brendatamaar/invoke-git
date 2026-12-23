//! B7: the sidebar's remote management, quick branch operations (merge,
//! rebase, delete a remote branch) and the read-only stash preview. A
//! child of `branch_panel`; the work runs through `shell::quick`, which
//! guards every write against what is on disk now.

use gpui::{SharedString, StatefulInteractiveElement};
use shell::quick::{QuickOps, QuickOutcome, RemoteInfo, StashPreview};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combine {
    Merge,
    Rebase,
}

/// The stash preview while it loads, once read, or when it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Preview {
    Loading,
    Ready(StashPreview),
    Failed(String),
}

/// The question before a merge or rebase.
pub fn combine_text(kind: Combine, current: &str, target: &str) -> String {
    match kind {
        Combine::Merge => format!(
            "Merge {target} into {current}? This adds a merge commit to {current}. If the \
             branches conflict, the merge pauses and you resolve it in Conflicts."
        ),
        Combine::Rebase => format!(
            "Rebase {current} onto {target}? The commits of {current} are replayed on top of \
             {target} and get new ids; a pushed branch then needs a force push. If they \
             conflict, the rebase pauses."
        ),
    }
}

/// The remote and branch of a short remote-branch name (`origin/feat/x`).
pub fn split_remote_branch(full: &str) -> Option<(&str, &str)> {
    full.split_once('/')
        .filter(|(remote, branch)| !remote.is_empty() && !branch.is_empty())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffLine {
    Added,
    Removed,
    Hunk,
    Header,
    Context,
}

pub fn classify_diff_line(line: &str) -> DiffLine {
    if line.starts_with("+++") || line.starts_with("---") || line.starts_with("diff --git") {
        DiffLine::Header
    } else if line.starts_with("@@") {
        DiffLine::Hunk
    } else if line.starts_with('+') {
        DiffLine::Added
    } else if line.starts_with('-') {
        DiffLine::Removed
    } else {
        DiffLine::Context
    }
}

/// Most diff lines the preview draws.
const PREVIEW_LINES: usize = 1500;

impl BranchPanel {
    fn core_busy(&self, cx: &Context<Self>) -> bool {
        self.session.read(cx).state.ops.running.is_some()
    }

    fn outcome(&mut self, text: impl Into<String>, error: bool, cx: &mut Context<Self>) {
        self.form = Form::Outcome {
            text: text.into(),
            error,
        };
        cx.notify();
    }

    /// Runs `job` off the UI thread and hands its result to `done`.
    fn start<T: Send + 'static>(
        &mut self,
        busy: &str,
        job: impl FnOnce(QuickOps) -> T + Send + 'static,
        done: impl FnOnce(&mut BranchPanel, T, &mut Context<BranchPanel>) + 'static,
        cx: &mut Context<Self>,
    ) {
        if self.core_busy(cx) {
            self.outcome(
                "Another operation is running. Try again when it finishes.",
                true,
                cx,
            );
            return;
        }
        self.form = Form::Busy(busy.to_owned());
        cx.notify();
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { job(ops) })
                .await;
            this.update(cx, |this, cx| done(this, result, cx)).ok();
        })
        .detach();
    }

    fn head_branch(&self, cx: &Context<Self>) -> Option<(String, Oid)> {
        match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => match &disk.head {
                invoke_core::Head::Branch { name, oid } => {
                    Some((format!("refs/heads/{}", name.0), oid.clone()))
                }
                _ => None,
            },
            Snapshot::NotRead => None,
        }
    }

    // ---- remotes -------------------------------------------------------

    pub(super) fn open_remotes(&mut self, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.form = Form::Remotes;
        self.reload_remotes(cx);
        cx.notify();
    }

    fn reload_remotes(&mut self, cx: &mut Context<Self>) {
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let list = cx
                .background_executor()
                .spawn(async move { ops.list_remotes() })
                .await;
            this.update(cx, |this, cx| {
                this.remotes = list.unwrap_or_default();
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn open_add_remote(&mut self, cx: &mut Context<Self>) {
        self.remote_name.update(cx, |e, cx| e.set_text("", cx));
        self.remote_url.update(cx, |e, cx| e.set_text("", cx));
        self.form = Form::AddRemote;
        cx.notify();
    }

    fn open_edit_remote(&mut self, remote: &RemoteInfo, cx: &mut Context<Self>) {
        self.remote_url
            .update(cx, |e, cx| e.set_text(&remote.url, cx));
        self.form = Form::EditRemote {
            name: remote.name.clone(),
            url: remote.url.clone(),
        };
        cx.notify();
    }

    pub(super) fn fetch_prune(&mut self, remote: Option<String>, cx: &mut Context<Self>) {
        self.menu_open = false;
        let label = remote.clone().unwrap_or_else(|| "all remotes".into());
        self.start(
            &format!("Fetching {label} and pruning deleted branches…"),
            move |ops| ops.fetch_prune(remote.as_deref()),
            |this, result, cx| match result {
                Ok(text) if text.is_empty() => {
                    this.outcome("Fetched. Nothing to prune.", false, cx)
                }
                Ok(text) => this.outcome(text, false, cx),
                Err(error) => this.outcome(error, true, cx),
            },
            cx,
        );
    }

    fn after_remote_write(&mut self, result: Result<(), String>, cx: &mut Context<Self>) {
        match result {
            Ok(()) => self.open_remotes(cx),
            Err(error) => self.outcome(error, true, cx),
        }
    }

    // ---- quick branch operations ----------------------------------------

    pub(super) fn open_combine(&mut self, kind: Combine, target: String, cx: &mut Context<Self>) {
        if self.head_branch(cx).is_none() {
            self.outcome("Check out a branch first.", true, cx);
            return;
        }
        self.form = Form::Combine { kind, target };
        cx.notify();
    }

    pub(super) fn open_delete_remote_branch(&mut self, full: &str, cx: &mut Context<Self>) {
        if let Some((remote, branch)) = split_remote_branch(full) {
            self.form = Form::DeleteRemoteBranch {
                remote: remote.to_owned(),
                branch: branch.to_owned(),
            };
            cx.notify();
        }
    }

    // ---- stash preview --------------------------------------------------

    pub(super) fn open_stash_preview(&mut self, index: usize, cx: &mut Context<Self>) {
        let entry = match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => disk.stashes.get(index).cloned(),
            Snapshot::NotRead => None,
        };
        let Some(entry) = entry else { return };
        let id = entry.id.clone();
        self.form = Form::StashPreview {
            index,
            id: id.clone(),
            label: entry.message,
            state: Preview::Loading,
        };
        cx.notify();
        let ops = self.session.read(cx).quick.clone();
        cx.spawn(async move |this, cx| {
            let read_id = id.clone();
            let result = cx
                .background_executor()
                .spawn(async move { ops.stash_preview(index, &read_id) })
                .await;
            this.update(cx, |this, cx| {
                if let Form::StashPreview {
                    id: open, state, ..
                } = &mut this.form
                    && *open == id
                {
                    *state = match result {
                        Ok(preview) => Preview::Ready(preview),
                        Err(error) => Preview::Failed(error),
                    };
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
    }

    // ---- confirming -----------------------------------------------------

    pub(super) fn submit_ops(&mut self, form: Form, cx: &mut Context<Self>) {
        match form {
            Form::AddRemote => {
                let name = self.remote_name.read(cx).text().trim().to_owned();
                let url = self.remote_url.read(cx).text().trim().to_owned();
                if invoke_core::validate_remote_name(&name).is_ok()
                    && invoke_core::validate_remote_url(&url).is_ok()
                {
                    self.start(
                        "Adding remote…",
                        move |ops| ops.add_remote(&name, &url),
                        |this, result, cx| this.after_remote_write(result, cx),
                        cx,
                    );
                }
            }
            Form::EditRemote { name, url: old } => {
                let url = self.remote_url.read(cx).text().trim().to_owned();
                if invoke_core::validate_remote_url(&url).is_ok() {
                    self.start(
                        "Saving remote URL…",
                        move |ops| ops.set_remote_url(&name, &old, &url),
                        |this, result, cx| this.after_remote_write(result, cx),
                        cx,
                    );
                }
            }
            Form::RemoveRemote { name, url } => self.start(
                "Removing remote…",
                move |ops| ops.remove_remote(&name, &url),
                |this, result, cx| this.after_remote_write(result, cx),
                cx,
            ),
            Form::DeleteRemoteBranch { remote, branch } => {
                let Some(oid) = self.oid_of(&format!("refs/remotes/{remote}/{branch}"), cx) else {
                    self.outcome("That remote branch is not in the refs any more.", true, cx);
                    return;
                };
                let done = format!("Deleted {remote}/{branch} on the remote.");
                self.start(
                    &format!("Deleting {remote}/{branch}…"),
                    move |ops| ops.delete_remote_branch(&remote, &branch, &oid),
                    move |this, result, cx| match result {
                        Ok(()) => this.outcome(done, false, cx),
                        Err(error) => this.outcome(error, true, cx),
                    },
                    cx,
                );
            }
            Form::Combine { kind, target } => {
                let (Some(current), Some(target_oid)) =
                    (self.head_branch(cx), self.oid_of(&target, cx))
                else {
                    self.outcome("The branches changed. Close this and try again.", true, cx);
                    return;
                };
                let label = short_ref_name(&target).to_owned();
                let busy = match kind {
                    Combine::Merge => format!("Merging {label}…"),
                    Combine::Rebase => format!("Rebasing onto {label}…"),
                };
                self.start(
                    &busy,
                    move |ops| match kind {
                        Combine::Merge => {
                            ops.merge_into_current((&current.0, &current.1), (&target, &target_oid))
                        }
                        Combine::Rebase => ops
                            .rebase_current_onto((&current.0, &current.1), (&target, &target_oid)),
                    },
                    move |this, result, cx| match result {
                        Ok(QuickOutcome::Done(text)) => {
                            let text = if text.is_empty() {
                                "Done.".to_owned()
                            } else {
                                text
                            };
                            this.outcome(text, false, cx)
                        }
                        Ok(QuickOutcome::Conflicts(text)) => this.outcome(
                            format!("Stopped on conflicts. Resolve them in Conflicts.\n{text}"),
                            true,
                            cx,
                        ),
                        Err(error) => this.outcome(error, true, cx),
                    },
                    cx,
                );
            }
            _ => {}
        }
    }

    // ---- rendering ------------------------------------------------------

    pub(super) fn ops_title(form: &Form) -> &'static str {
        match form {
            Form::Remotes => "Remotes",
            Form::AddRemote => "Add remote",
            Form::EditRemote { .. } => "Edit remote URL",
            Form::RemoveRemote { .. } => "Remove remote",
            Form::Combine {
                kind: Combine::Merge,
                ..
            } => "Merge into current branch",
            Form::Combine {
                kind: Combine::Rebase,
                ..
            } => "Rebase current branch",
            Form::DeleteRemoteBranch { .. } => "Delete remote branch",
            Form::StashPreview { .. } => "Stash preview",
            Form::Busy(_) => "Working",
            Form::Outcome { error: true, .. } => "Could not finish",
            Form::Outcome { .. } => "Done",
            _ => "",
        }
    }

    pub(super) fn render_ops_form(&self, cancel: Button, cx: &mut Context<Self>) -> gpui::Div {
        let p = cx.palette();
        let text = |s: String, color: Rgba| {
            div()
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(color))
                .child(s)
        };
        let col = || div().flex().flex_col().gap(px(SPACE_3));
        let row = || div().flex().flex_wrap().gap(px(SPACE_2)).pt(px(SPACE_1));
        match self.form.clone() {
            Form::Remotes => {
                let add = cx.entity();
                let all = cx.entity();
                let mut list = col();
                if self.remotes.is_empty() {
                    list = list.child(text("This repository has no remotes.".into(), p.ink_muted));
                }
                for (i, remote) in self.remotes.iter().enumerate() {
                    let (fetch, edit, remove) = (cx.entity(), cx.entity(), cx.entity());
                    let (f, e, r) = (remote.clone(), remote.clone(), remote.clone());
                    list = list.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(SPACE_2))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.))
                                    .child(text(remote.name.clone(), p.ink))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_style(&TEXT_SMALL, cx)
                                            .text_color(hsla(p.ink_faint))
                                            .child(remote.url.clone()),
                                    ),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rm-fetch-{i}")), "Fetch")
                                    .ghost()
                                    .compact()
                                    .on_click(move |_, _, cx| {
                                        let name = f.name.clone();
                                        fetch
                                            .update(cx, |pane, cx| pane.fetch_prune(Some(name), cx))
                                    }),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rm-edit-{i}")), "Edit")
                                    .ghost()
                                    .compact()
                                    .on_click(move |_, _, cx| {
                                        let remote = e.clone();
                                        edit.update(cx, |pane, cx| {
                                            pane.open_edit_remote(&remote, cx)
                                        })
                                    }),
                            )
                            .child(
                                Button::new(SharedString::from(format!("rm-del-{i}")), "Remove")
                                    .ghost()
                                    .compact()
                                    .on_click(move |_, _, cx| {
                                        let remote = r.clone();
                                        remove.update(cx, |pane, cx| {
                                            pane.form = Form::RemoveRemote {
                                                name: remote.name.clone(),
                                                url: remote.url.clone(),
                                            };
                                            cx.notify();
                                        })
                                    }),
                            ),
                    );
                }
                col().child(list).child(
                    row()
                        .child(
                            Button::new("remote-add-open", "Add remote")
                                .primary()
                                .on_click(move |_, _, cx| {
                                    add.update(cx, |pane, cx| pane.open_add_remote(cx))
                                }),
                        )
                        .child(
                            Button::new("remote-fetch-all", "Fetch all & prune").on_click(
                                move |_, _, cx| {
                                    all.update(cx, |pane, cx| pane.fetch_prune(None, cx))
                                },
                            ),
                        )
                        .child(cancel),
                )
            }
            Form::AddRemote => {
                let name = self.remote_name.read(cx).text().trim().to_owned();
                let url = self.remote_url.read(cx).text().trim().to_owned();
                let name_problem = invoke_core::validate_remote_name(&name).err();
                let url_problem = invoke_core::validate_remote_url(&url).err();
                let ok = cx.entity();
                col()
                    .child(self.remote_name.clone())
                    .child(self.remote_url.clone())
                    .children(
                        name_problem.filter(|_| !name.is_empty()).map(|p2| {
                            text(invoke_core::remote_name_problem_text(p2).into(), p.danger)
                        }),
                    )
                    .children(
                        url_problem
                            .filter(|_| !url.is_empty())
                            .map(|p2| text(invoke_core::url_problem_text(p2).into(), p.danger)),
                    )
                    .child(
                        row()
                            .child(
                                Button::new("remote-add", "Add remote")
                                    .primary()
                                    .disabled(name_problem.is_some() || url_problem.is_some())
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |pane, cx| pane.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    )
            }
            Form::EditRemote { name, url: old } => {
                let url = self.remote_url.read(cx).text().trim().to_owned();
                let problem = invoke_core::validate_remote_url(&url).err();
                let ok = cx.entity();
                col()
                    .child(text(format!("URL of {name}"), p.ink_muted))
                    .child(self.remote_url.clone())
                    .children(
                        problem
                            .filter(|_| !url.is_empty())
                            .map(|p2| text(invoke_core::url_problem_text(p2).into(), p.danger)),
                    )
                    .child(
                        row()
                            .child(
                                Button::new("remote-save", "Save")
                                    .primary()
                                    .disabled(problem.is_some() || url == old)
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |pane, cx| pane.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    )
            }
            Form::RemoveRemote { name, url } => {
                let ok = cx.entity();
                col()
                    .child(text(
                        format!(
                            "Remove remote {name} ({url})? Its remote-tracking branches are \
                             removed here too. Nothing changes on the server."
                        ),
                        p.ink,
                    ))
                    .child(
                        row()
                            .child(
                                Button::new("remote-remove", "Remove remote")
                                    .danger()
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |pane, cx| pane.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    )
            }
            Form::Combine { kind, target } => {
                let current = self
                    .head_branch(cx)
                    .map(|(full, _)| short_ref_name(&full).to_owned())
                    .unwrap_or_default();
                let ok = cx.entity();
                let label = match kind {
                    Combine::Merge => "Merge",
                    Combine::Rebase => "Rebase",
                };
                col()
                    .child(text(
                        combine_text(kind, &current, short_ref_name(&target)),
                        p.ink,
                    ))
                    .child(
                        row()
                            .child(Button::new("combine-run", label).primary().on_click(
                                move |_, _, cx| ok.update(cx, |pane, cx| pane.submit(false, cx)),
                            ))
                            .child(cancel),
                    )
            }
            Form::DeleteRemoteBranch { remote, branch } => {
                let ok = cx.entity();
                col()
                    .child(text(
                        format!(
                            "Delete branch {branch} on {remote}? It is removed from the server \
                             for everyone. This cannot be undone here."
                        ),
                        p.ink,
                    ))
                    .child(
                        row()
                            .child(
                                Button::new("remote-branch-delete", "Delete remote branch")
                                    .danger()
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |pane, cx| pane.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    )
            }
            Form::StashPreview {
                index,
                label,
                state,
                ..
            } => {
                let (apply, pop, drop_) = (cx.entity(), cx.entity(), cx.entity());
                let mut body =
                    col().child(text(format!("stash@{{{index}}} · {label}"), p.ink_muted));
                match &state {
                    Preview::Loading => {
                        body = body.child(text("Reading the stash…".into(), p.ink_faint))
                    }
                    Preview::Failed(error) => body = body.child(text(error.clone(), p.danger)),
                    Preview::Ready(preview) => {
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
                        for line in preview.diff.lines().take(PREVIEW_LINES) {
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
                        if preview.truncated || preview.diff.lines().count() > PREVIEW_LINES {
                            diff = diff.child(text("The diff is cut here.".into(), p.ink_faint));
                        }
                        body = body
                            .child(
                                div()
                                    .id("stash-files")
                                    .max_h(px(96.))
                                    .overflow_y_scroll()
                                    .child(files),
                            )
                            .child(
                                div()
                                    .id("stash-diff")
                                    .max_h(px(280.))
                                    .overflow_y_scroll()
                                    .rounded(px(RADIUS_SM))
                                    .border_1()
                                    .border_color(hsla(p.line))
                                    .child(diff),
                            );
                    }
                }
                body.child(
                    row()
                        .child(Button::new("stash-prev-apply", "Apply").primary().on_click(
                            move |_, _, cx| {
                                apply.update(cx, |pane, cx| {
                                    pane.stash(index, StashOp::Apply, cx);
                                    pane.close(cx);
                                })
                            },
                        ))
                        .child(
                            Button::new("stash-prev-pop", "Pop").on_click(move |_, _, cx| {
                                pop.update(cx, |pane, cx| {
                                    pane.stash(index, StashOp::Pop, cx);
                                    pane.close(cx);
                                })
                            }),
                        )
                        .child(Button::new("stash-prev-drop", "Drop…").danger().on_click(
                            move |_, _, cx| {
                                drop_.update(cx, |pane, cx| pane.ask_to_drop(index, cx))
                            },
                        ))
                        .child(cancel),
                )
            }
            Form::Busy(what) => col()
                .child(text(what, p.ink_muted))
                .child(row().child(cancel)),
            Form::Outcome {
                text: message,
                error,
            } => col()
                .child(
                    div()
                        .max_h(px(240.))
                        .overflow_hidden()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(if error { p.danger } else { p.ink }))
                        .child(message),
                )
                .child(row().child(cancel)),
            _ => unreachable!("only B7 forms are rendered here"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_branches_split_at_the_first_slash() {
        assert_eq!(
            split_remote_branch("origin/feat/x"),
            Some(("origin", "feat/x"))
        );
        assert_eq!(split_remote_branch("origin"), None);
        assert_eq!(split_remote_branch("/x"), None);
        assert_eq!(split_remote_branch("origin/"), None);
    }

    #[test]
    fn diff_lines_are_classified() {
        assert_eq!(classify_diff_line("+a"), DiffLine::Added);
        assert_eq!(classify_diff_line("-a"), DiffLine::Removed);
        assert_eq!(classify_diff_line("+++ b/x"), DiffLine::Header);
        assert_eq!(classify_diff_line("--- a/x"), DiffLine::Header);
        assert_eq!(classify_diff_line("@@ -1 +1 @@"), DiffLine::Hunk);
        assert_eq!(classify_diff_line(" ctx"), DiffLine::Context);
        assert_eq!(classify_diff_line(""), DiffLine::Context);
    }

    #[test]
    fn the_questions_name_both_branches() {
        for kind in [Combine::Merge, Combine::Rebase] {
            let text = combine_text(kind, "main", "feat");
            assert!(text.contains("main") && text.contains("feat"));
        }
    }
}
