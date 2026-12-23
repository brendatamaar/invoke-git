//! The sidebar of a repo tab: branches, remotes, tags and stashes, with the
//! forms to create, rename and delete a branch. It only sends events; the
//! core checks every request against the fresh snapshot and refuses what
//! cannot run (an existing name, the checked-out branch, a busy repo), and
//! the repo view shows the refusal.

use std::collections::HashSet;
use std::path::PathBuf;

use gpui::{
    AnchoredPositionMode, AppContext, ClipboardItem, Context, Entity, EventEmitter, Focusable,
    InteractiveElement, IntoElement, KeyDownEvent, MouseButton, ParentElement, Render, Styled,
    Subscription, Window, anchored, deferred, div, point, px,
};
use invoke_core::{
    BranchName, BranchStart, CommitMessage, Event, NameProblem, Oid, RefName, RefsSnapshot,
    RepoPath, Snapshot, SubmoduleOp, TagName, WorktreeEntry, WorktreeSpec, same_worktree_path,
    validate_worktree_path,
};
use tokens::{
    DIALOG, RADIUS_LG, RADIUS_SM, ROW_LIST, Rgba, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, SPACE_4,
    SPACE_6, TEXT_CODE_SMALL, TEXT_SMALL, TEXT_TITLE,
};
use ui::convert::{hsla, shadows};
use ui::{
    Button, CheckState, Checkbox, Divider, EditorEvent, IconName, RefSection, SideAction, Sidebar,
    TextEditor, TextStyleExt, ThemeExt, ref_lists, visible_rows,
};

use crate::session::RepoSession;

#[path = "branch_ops.rs"]
pub(crate) mod ops;
use ops::{Combine, Preview};

/// Events emitted upward to `RepoView` / `Workspace` (P10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BranchPanelEvent {
    OpenWorktree(PathBuf),
}

/// What the form above the list is for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Form {
    None,
    /// A new branch, from `HEAD` or from a ref's commit (its short name and
    /// oid: "New branch from here").
    Create {
        from: Option<(String, Oid)>,
    },
    Rename(BranchName),
    Delete {
        name: BranchName,
        force: bool,
    },
    CreateTag {
        annotated: bool,
    },
    ManageTag,
    DeleteRemoteTag {
        remote: String,
        name: TagName,
    },
    /// Save the local changes as a stash.
    Stash {
        untracked: bool,
    },
    /// Ask before a stash entry is thrown away.
    DropStash {
        id: Oid,
        label: String,
        newest: bool,
    },
    /// P10: create a linked worktree.
    AddWorktree {
        create_branch: bool,
    },
    /// P10: confirm removing a linked worktree.
    RemoveWorktree {
        path: String,
        label: String,
        locked: bool,
        force: bool,
    },
    /// B7: the remotes list, and forms to add, edit and remove one.
    Remotes,
    AddRemote,
    EditRemote {
        name: String,
        url: String,
    },
    RemoveRemote {
        name: String,
        url: String,
    },
    /// B7: merge or rebase the current branch with the full ref `target`.
    Combine {
        kind: Combine,
        target: String,
    },
    DeleteRemoteBranch {
        remote: String,
        branch: String,
    },
    /// B7: read-only preview of a stash before Apply / Pop / Drop.
    StashPreview {
        index: usize,
        id: Oid,
        label: String,
        state: Preview,
    },
    /// B7: a quick operation is running, or has just ended.
    Busy(String),
    Outcome {
        text: String,
        error: bool,
    },
}

/// Why a typed name is not a branch name, in words.
pub fn name_problem_text(problem: NameProblem) -> &'static str {
    match problem {
        NameProblem::Empty => "Type a name.",
        NameProblem::Reserved => "HEAD is git's own name for the current commit.",
        NameProblem::LeadingDash => "A name cannot start with a dash.",
        NameProblem::BadSlash => "A name cannot start or end with a slash, or have an empty part.",
        NameProblem::BadDot => "A part of a name cannot start with a dot or end with .lock.",
        NameProblem::BadAt => "A name cannot contain @{ or be just @.",
        NameProblem::BadCharacter => {
            "A name cannot contain spaces or any of ~ ^ : ? * [ and backslash."
        }
    }
}

/// The local name for checking out `origin/feature/x`: everything after the
/// first slash.
pub fn local_name_of(remote_branch: &str) -> &str {
    remote_branch
        .split_once('/')
        .map_or(remote_branch, |(_, name)| name)
}

/// Checking out `origin/x` (a remote branch, by its short name): switch to
/// the local `x` if there is one, else create `x` at the remote's commit
/// and switch to it. `None` when the remote branch is not in the refs.
pub fn checkout_remote(remote_branch: &str, refs: &RefsSnapshot) -> Option<Event> {
    let local = local_name_of(remote_branch).to_owned();
    if refs
        .refs
        .contains_key(&RefName(format!("refs/heads/{local}")))
    {
        return Some(Event::BranchSwitchRequested(BranchName(local)));
    }
    let at = refs
        .refs
        .get(&RefName(format!("refs/remotes/{remote_branch}")))?;
    Some(Event::BranchCreateRequested {
        name: local,
        at: BranchStart::Commit(at.clone()),
        switch: true,
    })
}

/// `refs/heads/main` → `main`, `refs/remotes/origin/x` → `origin/x`,
/// `refs/tags/v1` → `v1`; anything else as it is.
pub fn short_ref_name(full: &str) -> &str {
    ["refs/heads/", "refs/remotes/", "refs/tags/"]
        .into_iter()
        .find_map(|prefix| full.strip_prefix(prefix))
        .unwrap_or(full)
}

/// What the drop question says. Only the newest stash can be put back by
/// Undo (a stash below it cannot go back to its place).
pub fn drop_text(label: &str, newest: bool) -> String {
    let what =
        format!("Drop stash {label}? The changes saved in it are removed from the stash list.");
    if newest {
        format!("{what} You can undo this.")
    } else {
        format!("{what} This cannot be undone, because it is not the newest stash.")
    }
}

/// The line under the stash message: what will and will not be saved.
pub fn stash_hint(has_changes: bool, untracked: bool) -> &'static str {
    match (has_changes, untracked) {
        (false, _) => "There are no local changes to stash.",
        (true, true) => "Saves staged, unstaged and new files, then restores a clean tree.",
        (true, false) => "Saves staged and unstaged changes of tracked files; new files stay.",
    }
}

pub struct BranchPanel {
    session: Entity<RepoSession>,
    filter: Entity<TextEditor>,
    editor: Entity<TextEditor>,
    /// The stash message.
    message: Entity<TextEditor>,
    tag_name: Entity<TextEditor>,
    tag_message: Entity<TextEditor>,
    tag_remote: Entity<TextEditor>,
    wt_path: Entity<TextEditor>,
    wt_branch: Entity<TextEditor>,
    /// B7: remote name and URL fields, and the remotes last read.
    remote_name: Entity<TextEditor>,
    remote_url: Entity<TextEditor>,
    remotes: Vec<shell::quick::RemoteInfo>,
    /// Collapsed sections (titles) and remotes (`remote:<name>`).
    collapsed: HashSet<String>,
    /// Lists showing all rows past the "Show N more" limit.
    expanded: HashSet<String>,
    menu_open: bool,
    form: Form,
    /// The commit the tag form tags; `None` tags `HEAD`.
    tag_at: Option<Oid>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<BranchPanelEvent> for BranchPanel {}

impl BranchPanel {
    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let filter = cx.new(|cx| {
            TextEditor::new("Filter refs", 1, cx)
                .single_line()
                .leading_icon(IconName::Search)
                .subtle()
        });
        let editor = cx.new(|cx| TextEditor::new("Branch name", 1, cx).single_line());
        let message = cx.new(|cx| TextEditor::new("Message (optional)", 1, cx).single_line());
        let tag_name = cx.new(|cx| TextEditor::new("Tag name", 1, cx).single_line());
        let tag_message = cx.new(|cx| TextEditor::new("Tag message", 3, cx));
        let tag_remote = cx.new(|cx| TextEditor::new("Remote name", 1, cx).single_line());
        let wt_path = cx.new(|cx| TextEditor::new("Worktree folder path", 1, cx).single_line());
        let wt_branch = cx.new(|cx| TextEditor::new("Branch name", 1, cx).single_line());
        let remote_name = cx.new(|cx| TextEditor::new("Remote name", 1, cx).single_line());
        let remote_url = cx.new(|cx| TextEditor::new("Remote URL", 1, cx).single_line());
        let mut subscriptions = vec![
            cx.subscribe(&filter, |_, _, _: &EditorEvent, cx| cx.notify()),
            cx.subscribe(&editor, |this, _, event: &EditorEvent, cx| match event {
                EditorEvent::Changed => cx.notify(),
                EditorEvent::Submit => this.submit(false, cx),
            }),
            cx.subscribe(&message, |this, _, event: &EditorEvent, cx| match event {
                EditorEvent::Changed => cx.notify(),
                EditorEvent::Submit => this.submit(false, cx),
            }),
            cx.observe(&session, |_, _, cx| cx.notify()),
        ];
        for field in [
            &tag_name,
            &tag_message,
            &tag_remote,
            &wt_path,
            &wt_branch,
            &remote_name,
            &remote_url,
        ] {
            subscriptions.push(cx.subscribe(field, |_, _, _: &EditorEvent, cx| cx.notify()));
        }
        Self {
            session,
            filter,
            editor,
            message,
            tag_name,
            tag_message,
            tag_remote,
            wt_path,
            wt_branch,
            remote_name,
            remote_url,
            remotes: Vec::new(),
            collapsed: RefSection::ALL
                .into_iter()
                .filter(|section| *section != RefSection::Branches)
                .map(|section| section.title().to_owned())
                .collect(),
            expanded: HashSet::new(),
            menu_open: false,
            form: Form::None,
            tag_at: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn open_create_branch(&mut self, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.open(Form::Create { from: None }, "", cx);
    }

    /// "New branch from here": the create form, starting at the commit the
    /// full ref `full` is on (an annotated tag is peeled to its commit).
    fn open_create_branch_from(&mut self, full: &str, cx: &mut Context<Self>) {
        let oid = match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => full
                .strip_prefix("refs/tags/")
                .and_then(|tag| disk.refs.peeled_tags.get(&TagName(tag.to_owned())))
                .or_else(|| disk.refs.refs.get(&RefName(full.to_owned())))
                .cloned(),
            Snapshot::NotRead => None,
        };
        let Some(oid) = oid else { return };
        self.menu_open = false;
        self.open(
            Form::Create {
                from: Some((short_ref_name(full).to_owned(), oid)),
            },
            "",
            cx,
        );
    }

    /// "Create Branch Here" on a commit row.
    pub fn open_create_branch_at(&mut self, oid: Oid, cx: &mut Context<Self>) {
        self.menu_open = false;
        let label = ui::short_hash(oid.as_hex()).to_owned();
        self.open(
            Form::Create {
                from: Some((label, oid)),
            },
            "",
            cx,
        );
    }

    /// "Create Tag Here" on a commit row.
    pub fn open_create_tag_at(&mut self, oid: Oid, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.tag_at = Some(oid);
        self.open_tag(Form::CreateTag { annotated: false }, "", cx);
    }

    pub fn open_stash(&mut self, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.ask_to_stash(cx);
    }

    pub fn open_create_tag(&mut self, cx: &mut Context<Self>) {
        self.menu_open = false;
        self.tag_at = None;
        self.open_tag(Form::CreateTag { annotated: false }, "", cx);
    }

    fn deliver(&self, event: Event, cx: &mut Context<Self>) {
        self.session.update(cx, |session, cx| {
            // P20 (F1 C3): never wipe a lasting ReadFailed notice when a
            // branch action is sent; other notices still clear so a repeated
            // refusal re-triggers the stuck banner.
            if !matches!(
                session.state.notice,
                Some(invoke_core::Notice::ReadFailed { .. })
            ) {
                session.deliver(Event::NoticeDismissed, cx);
            }
            session.deliver(event, cx)
        });
    }

    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.menu_open {
            self.menu_open = false;
            cx.notify();
            return true;
        }
        if !matches!(self.form, Form::None) {
            self.close(cx);
            return true;
        }
        false
    }

    fn open(&mut self, form: Form, text: &str, cx: &mut Context<Self>) {
        self.form = form;
        self.editor
            .update(cx, |editor, cx| editor.set_text(text, cx));
        cx.notify();
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        self.form = Form::None;
        cx.notify();
    }

    /// The oid a `refs/...` name points at, in the newest read.
    fn oid_of(&self, name: &str, cx: &Context<Self>) -> Option<Oid> {
        match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => disk.refs.refs.get(&RefName(name.to_owned())).cloned(),
            Snapshot::NotRead => None,
        }
    }

    fn action(&mut self, action: SideAction, cx: &mut Context<Self>) {
        match action {
            SideAction::Switch(name) => {
                self.deliver(Event::BranchSwitchRequested(BranchName(name)), cx)
            }
            SideAction::Rename(name) => {
                let text = name.clone();
                self.open(Form::Rename(BranchName(name)), &text, cx)
            }
            SideAction::Delete(name) => self.open(
                Form::Delete {
                    name: BranchName(name),
                    force: false,
                },
                "",
                cx,
            ),
            SideAction::CheckOutRemote(remote_branch) => {
                let event = match &self.session.read(cx).state.snapshot {
                    Snapshot::Read { disk, .. } => checkout_remote(&remote_branch, &disk.refs),
                    Snapshot::NotRead => None,
                };
                if let Some(event) = event {
                    self.deliver(event, cx);
                }
            }
            SideAction::MergeInto(target) => self.open_combine(Combine::Merge, target, cx),
            SideAction::RebaseOnto(target) => self.open_combine(Combine::Rebase, target, cx),
            SideAction::DeleteRemoteBranch(full) => self.open_delete_remote_branch(&full, cx),
            SideAction::StashPreview(index) => self.open_stash_preview(index, cx),
            SideAction::StashApply(index) => self.stash(index, StashOp::Apply, cx),
            SideAction::StashPop(index) => self.stash(index, StashOp::Pop, cx),
            SideAction::StashDrop(index) => self.ask_to_drop(index, cx),
            SideAction::ManageTag(name) => self.open_tag(Form::ManageTag, &name, cx),
            SideAction::WorktreeOpen(path) => {
                cx.emit(BranchPanelEvent::OpenWorktree(PathBuf::from(path)));
            }
            SideAction::WorktreeRemove(path) => self.ask_to_remove_worktree(&path, cx),
            SideAction::SubmoduleUpdate(path) => self.deliver(
                Event::SubmoduleRequested {
                    op: SubmoduleOp::UpdateInitRecursive,
                    path: path.map(RepoPath),
                },
                cx,
            ),
            SideAction::SubmoduleSync(path) => self.deliver(
                Event::SubmoduleRequested {
                    op: SubmoduleOp::SyncRecursive,
                    path: path.map(RepoPath),
                },
                cx,
            ),
            SideAction::NewBranchFrom(full) => self.open_create_branch_from(&full, cx),
            SideAction::CopyName(text) => cx.write_to_clipboard(ClipboardItem::new_string(text)),
            SideAction::ToggleSection(key) => {
                if !self.collapsed.remove(&key) {
                    self.collapsed.insert(key);
                }
                cx.notify();
            }
            SideAction::ToggleShowAll(key) => {
                if !self.expanded.remove(&key) {
                    self.expanded.insert(key);
                }
                cx.notify();
            }
            SideAction::SectionAction(section) => match section {
                RefSection::Branches => self.open_create_branch(cx),
                RefSection::Tags => self.open_create_tag(cx),
                RefSection::Stashes => self.open_stash(cx),
                RefSection::Worktrees => self.open_add_worktree(cx),
                RefSection::Remotes => self.open_remotes(cx),
                RefSection::Submodules => {}
            },
        }
    }

    fn open_add_worktree(&mut self, cx: &mut Context<Self>) {
        self.wt_path
            .update(cx, |editor, cx| editor.set_text("", cx));
        self.wt_branch
            .update(cx, |editor, cx| editor.set_text("", cx));
        self.form = Form::AddWorktree {
            create_branch: true,
        };
        cx.notify();
    }

    fn ask_to_remove_worktree(&mut self, path: &str, cx: &mut Context<Self>) {
        let entry = match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => disk
                .advanced
                .worktrees
                .iter()
                .find(|wt| same_worktree_path(&wt.path, path))
                .cloned(),
            Snapshot::NotRead => None,
        };
        if let Some(wt) = entry {
            self.form = remove_worktree_form(&wt);
            cx.notify();
        }
    }

    fn open_tag(&mut self, form: Form, name: &str, cx: &mut Context<Self>) {
        self.tag_name
            .update(cx, |editor, cx| editor.set_text(name, cx));
        self.tag_message
            .update(cx, |editor, cx| editor.set_text("", cx));
        self.form = form;
        cx.notify();
    }

    fn tag_name(&self, cx: &Context<Self>) -> Result<TagName, NameProblem> {
        TagName::parse(self.tag_name.read(cx).text().trim())
    }

    fn tag_remote(&self, cx: &Context<Self>) -> String {
        self.tag_remote.read(cx).text().trim().to_owned()
    }

    fn send_tag(&mut self, event: Event, cx: &mut Context<Self>) {
        self.deliver(event, cx);
        self.close(cx);
    }

    fn render_tag_form(&self, cancel: Button, cx: &mut Context<Self>) -> gpui::Div {
        let p = cx.palette();
        let label = |text: String| {
            div()
                .text_style(&TEXT_SMALL, cx)
                .text_color(hsla(p.ink))
                .child(text)
        };
        let name = self.tag_name(cx);
        let form = div().flex().flex_col().gap(px(SPACE_3));
        match &self.form {
            Form::CreateTag { annotated } => {
                let annotated = *annotated;
                let missing_message =
                    annotated && CommitMessage::parse(self.tag_message.read(cx).text()).is_err();
                let toggle = cx.entity();
                let submit = cx.entity();
                let manage = cx.entity();
                form.child(self.tag_name.clone())
                    .children(
                        name.as_ref()
                            .err()
                            .filter(|_| !self.tag_name.read(cx).text().is_empty())
                            .map(|problem| label(name_problem_text(*problem).into())),
                    )
                    .child(
                        Checkbox::new(
                            "tag-annotated",
                            if annotated {
                                CheckState::Checked
                            } else {
                                CheckState::Unchecked
                            },
                        )
                        .label("Annotated tag")
                        .on_click(move |_, _, cx| {
                            toggle.update(cx, |pane, cx| {
                                pane.form = Form::CreateTag {
                                    annotated: !annotated,
                                };
                                cx.notify();
                            })
                        }),
                    )
                    .children(annotated.then_some(self.tag_message.clone()))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(SPACE_2))
                            .pt(px(SPACE_1))
                            .child(
                                Button::new("tag-create", "Create")
                                    .primary()
                                    .disabled(name.is_err() || missing_message)
                                    .on_click(move |_, _, cx| {
                                        submit.update(cx, |pane, cx| pane.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    )
                    .child(
                        Button::new("tag-manage-open", "Manage tags")
                            .ghost()
                            .compact()
                            .on_click(move |_, _, cx| {
                                manage.update(cx, |pane, cx| {
                                    pane.form = Form::ManageTag;
                                    cx.notify();
                                })
                            }),
                    )
            }
            Form::ManageTag => {
                let local = name
                    .as_ref()
                    .ok()
                    .and_then(|name| self.oid_of(&format!("refs/tags/{}", name.0), cx))
                    .is_some();
                let remote = self.tag_remote(cx);
                let no_remote = remote.is_empty();
                let push = cx.entity();
                let delete = cx.entity();
                let remote_delete = cx.entity();
                form.child(self.tag_name.clone())
                    .children(
                        name.as_ref()
                            .err()
                            .filter(|_| !self.tag_name.read(cx).text().is_empty())
                            .map(|problem| label(name_problem_text(*problem).into())),
                    )
                    .child(self.tag_remote.clone())
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(SPACE_2))
                            .pt(px(SPACE_1))
                            .child(
                                Button::new("tag-push", "Push")
                                    .disabled(!local || no_remote)
                                    .on_click(move |_, _, cx| {
                                        push.update(cx, |pane, cx| {
                                            if let Ok(name) = pane.tag_name(cx) {
                                                let remote = pane.tag_remote(cx);
                                                pane.send_tag(
                                                    Event::TagPushRequested { remote, name },
                                                    cx,
                                                );
                                            }
                                        })
                                    }),
                            )
                            .child(
                                Button::new("tag-delete", "Delete local")
                                    .danger()
                                    .disabled(!local)
                                    .on_click(move |_, _, cx| {
                                        delete.update(cx, |pane, cx| {
                                            if let Ok(name) = pane.tag_name(cx) {
                                                pane.send_tag(Event::TagDeleteRequested(name), cx);
                                            }
                                        })
                                    }),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(SPACE_2))
                            .pt(px(SPACE_1))
                            .child(
                                Button::new("tag-remote-delete", "Delete remote")
                                    .danger()
                                    .disabled(name.is_err() || no_remote)
                                    .on_click(move |_, _, cx| {
                                        remote_delete.update(cx, |pane, cx| {
                                            if let Ok(name) = pane.tag_name(cx) {
                                                pane.form = Form::DeleteRemoteTag {
                                                    remote: pane.tag_remote(cx),
                                                    name,
                                                };
                                                cx.notify();
                                            }
                                        })
                                    }),
                            )
                            .child(cancel),
                    )
            }
            Form::DeleteRemoteTag { remote, name } => {
                let confirm = cx.entity();
                form.child(label(format!(
                    "Delete tag {} on {remote}? This cannot be undone.",
                    name.0
                )))
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap(px(SPACE_2))
                        .pt(px(SPACE_1))
                        .child(
                            Button::new("tag-confirm-delete", "Delete remote")
                                .danger()
                                .on_click(move |_, _, cx| {
                                    confirm.update(cx, |pane, cx| pane.submit(false, cx))
                                }),
                        )
                        .child(cancel),
                )
            }
            _ => unreachable!("only tag forms are rendered here"),
        }
    }

    /// Opens the question before a stash entry is dropped.
    fn ask_to_drop(&mut self, index: usize, cx: &mut Context<Self>) {
        let entry = match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => disk.stashes.get(index).cloned(),
            Snapshot::NotRead => None,
        };
        if let Some(entry) = entry {
            self.open(
                Form::DropStash {
                    id: entry.id,
                    label: entry.message,
                    newest: index == 0,
                },
                "",
                cx,
            );
        }
    }

    /// Opens the form that saves the local changes as a stash.
    fn ask_to_stash(&mut self, cx: &mut Context<Self>) {
        self.message
            .update(cx, |message, cx| message.set_text("", cx));
        self.form = Form::Stash { untracked: false };
        cx.notify();
    }

    fn stash(&mut self, index: usize, op: StashOp, cx: &mut Context<Self>) {
        let id = match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => disk.stashes.get(index).map(|entry| entry.id.clone()),
            Snapshot::NotRead => None,
        };
        let Some(id) = id else { return };
        self.deliver(
            match op {
                StashOp::Apply => Event::StashApplyRequested(id),
                StashOp::Pop => Event::StashPopRequested(id),
            },
            cx,
        );
    }

    /// The form's main button (or Enter in its field).
    fn submit(&mut self, switch: bool, cx: &mut Context<Self>) {
        let text = self.editor.read(cx).text().trim().to_owned();
        match self.form.clone() {
            Form::None => {}
            Form::CreateTag { annotated } => {
                let message = annotated.then(|| self.tag_message.read(cx).text().to_owned());
                if let Ok(name) = self.tag_name(cx)
                    && message
                        .as_deref()
                        .is_none_or(|text| CommitMessage::parse(text).is_ok())
                {
                    self.send_tag(
                        Event::TagCreateRequested {
                            name: name.0,
                            at: self
                                .tag_at
                                .clone()
                                .map_or(BranchStart::Head, BranchStart::Commit),
                            message,
                        },
                        cx,
                    );
                }
            }
            Form::ManageTag => {}
            Form::DeleteRemoteTag { remote, name } => {
                self.send_tag(Event::RemoteTagDeleteRequested { remote, name }, cx);
            }
            Form::Create { from } => {
                if BranchName::parse(&text).is_ok() {
                    self.deliver(
                        Event::BranchCreateRequested {
                            name: text,
                            at: from.map_or(BranchStart::Head, |(_, oid)| BranchStart::Commit(oid)),
                            switch,
                        },
                        cx,
                    );
                    self.close(cx);
                }
            }
            Form::Rename(from) => {
                if BranchName::parse(&text).is_ok() {
                    self.deliver(Event::BranchRenameRequested { from, to: text }, cx);
                    self.close(cx);
                }
            }
            Form::Stash { untracked } => {
                let message = self.message.read(cx).text().to_owned();
                self.deliver(
                    Event::StashSaveRequested {
                        message,
                        include_untracked: untracked,
                    },
                    cx,
                );
                self.close(cx);
            }
            Form::DropStash { id, .. } => {
                self.deliver(Event::StashDropRequested(id), cx);
                self.close(cx);
            }
            Form::Delete { name, force } => {
                self.deliver(Event::BranchDeleteRequested { name, force }, cx);
                self.close(cx);
            }
            Form::AddWorktree { create_branch } => {
                let path = self.wt_path.read(cx).text().trim().to_owned();
                let branch = self.wt_branch.read(cx).text().trim().to_owned();
                if validate_worktree_path(&path).is_ok() && BranchName::parse(&branch).is_ok() {
                    let spec = if create_branch {
                        WorktreeSpec::NewBranch {
                            name: branch,
                            at: BranchStart::Head,
                        }
                    } else {
                        WorktreeSpec::ExistingBranch(BranchName(branch))
                    };
                    self.deliver(Event::WorktreeAddRequested { path, spec }, cx);
                    self.close(cx);
                }
            }
            Form::RemoveWorktree { path, force, .. } => {
                self.deliver(Event::WorktreeRemoveRequested { path, force }, cx);
                self.close(cx);
            }
            other => self.submit_ops(other, cx),
        }
    }
}

#[derive(Clone, Copy)]
enum StashOp {
    Apply,
    Pop,
}

impl BranchPanel {
    /// The `+` menu: one line per item, anchored to the sidebar's left edge
    /// so it is never cut off; submodule and LFS items only when used.
    fn render_create_menu(
        &self,
        has_changes: bool,
        has_submodules: bool,
        has_lfs: bool,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let entity = cx.entity();
        let item = |id: &'static str,
                    icon: IconName,
                    label: &'static str,
                    run: fn(&mut BranchPanel, &mut Context<BranchPanel>)| {
            let entity = entity.clone();
            ui::MenuItem::new(id, icon, label).on_click(move |_, _, cx| {
                entity.update(cx, |pane, cx| {
                    pane.menu_open = false;
                    run(pane, cx);
                    cx.notify();
                })
            })
        };
        let close = cx.entity();
        let mut menu = ui::menu_surface("sidebar-create-menu", SIDEBAR - SPACE_4, cx)
            .absolute()
            .left(px(0.))
            .top(px(SPACE_2 + ROW_LIST + SPACE_1))
            .on_mouse_down_out(move |_, _, cx| {
                // Swallow the press so the `+` that opened this does not reopen it.
                cx.stop_propagation();
                close.update(cx, |pane, cx| {
                    pane.menu_open = false;
                    cx.notify();
                });
            })
            .child(item(
                "menu-new-branch",
                IconName::Branch,
                "New branch",
                |pane, cx| pane.open_create_branch(cx),
            ))
            .child(item(
                "menu-new-tag",
                IconName::Tag,
                "New tag",
                |pane, cx| pane.open_create_tag(cx),
            ))
            .child(
                item(
                    "menu-stash",
                    IconName::Stash,
                    "Stash changes",
                    |pane, cx| pane.open_stash(cx),
                )
                .disabled(!has_changes),
            )
            .child(item(
                "menu-new-worktree",
                IconName::Worktree,
                "Add worktree",
                |pane, cx| pane.open_add_worktree(cx),
            ))
            .child(item(
                "menu-remotes",
                IconName::Cloud,
                "Manage remotes",
                |pane, cx| pane.open_remotes(cx),
            ))
            .child(item(
                "menu-fetch-prune",
                IconName::Fetch,
                "Fetch all & prune",
                |pane, cx| pane.fetch_prune(None, cx),
            ));
        if has_submodules || has_lfs {
            menu = menu
                .child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()))
                .child(ui::menu_label("REPOSITORY", cx));
        }
        if has_submodules {
            menu = menu.child(item(
                "submodules-update-all",
                IconName::Refresh,
                "Update submodules",
                |pane, cx| {
                    pane.deliver(
                        Event::SubmoduleRequested {
                            op: SubmoduleOp::UpdateInitRecursive,
                            path: None,
                        },
                        cx,
                    )
                },
            ));
        }
        if has_lfs {
            menu = menu.child(item(
                "lfs-pull-all",
                IconName::Fetch,
                "Pull LFS objects",
                |pane, cx| pane.deliver(Event::LfsPullRequested { path: None }, cx),
            ));
        }
        deferred(menu).with_priority(1)
    }

    /// `/` focuses the filter while the sidebar has focus (never from a
    /// text field: the filter itself, or a form's fields).
    fn on_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let stroke = &event.keystroke;
        let slash = stroke.key == "/" || stroke.key_char.as_deref() == Some("/");
        if !slash
            || stroke.modifiers.control
            || stroke.modifiers.alt
            || stroke.modifiers.platform
            || self.form != Form::None
            || self.filter.focus_handle(cx).is_focused(window)
        {
            return;
        }
        cx.stop_propagation();
        self.menu_open = false;
        self.filter.update(cx, |ed, cx| ed.focus(window, cx));
        cx.notify();
    }
}

impl Render for BranchPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let (lists, has_changes, has_submodules, has_lfs) =
            match &self.session.read(cx).state.snapshot {
                Snapshot::Read { disk, .. } => (
                    ref_lists(&disk.refs, &disk.head, &disk.stashes, &disk.advanced),
                    disk.status.unstaged().next().is_some()
                        || disk.status.staged().next().is_some(),
                    !disk.advanced.submodules.is_empty(),
                    disk.advanced.lfs.detected,
                ),
                Snapshot::NotRead => (Default::default(), false, false, false),
            };
        let query = self.filter.read(cx).text().to_owned();
        let rows = visible_rows(&lists, &query, &self.collapsed, &self.expanded);

        let this = cx.entity();
        let create_menu = self
            .menu_open
            .then(|| self.render_create_menu(has_changes, has_submodules, has_lfs, cx));
        let show_slash_hint = query.is_empty() && !self.filter.focus_handle(cx).is_focused(window);
        let escape = cx.entity();
        let toggle_menu = cx.entity();
        let header = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .gap(px(SPACE_1))
            .px(px(SPACE_2))
            .pt(px(SPACE_2))
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_w(px(0.))
                    // Esc clears the filter (and leaves Esc alone when empty).
                    .on_key_down(move |event: &KeyDownEvent, _, cx| {
                        if event.keystroke.key == "escape" {
                            escape.update(cx, |pane, cx| {
                                if !pane.filter.read(cx).is_empty() {
                                    cx.stop_propagation();
                                    pane.filter.update(cx, |ed, cx| ed.set_text("", cx));
                                }
                            });
                        }
                    })
                    .child(self.filter.clone())
                    .children(show_slash_hint.then(|| {
                        div()
                            .absolute()
                            .top(px(0.))
                            .bottom(px(0.))
                            .right(px(SPACE_2))
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .px(px(SPACE_1))
                                    .rounded(px(RADIUS_SM))
                                    .border_1()
                                    .border_color(hsla(p.line))
                                    .text_style(&TEXT_SMALL, cx)
                                    .text_color(hsla(p.ink_faint))
                                    .child("/"),
                            )
                    })),
            )
            .child(
                Button::new("sidebar-create", "")
                    .tooltip("Create")
                    .icon(IconName::Plus)
                    .ghost()
                    .square()
                    .on_click(move |_, _, cx| {
                        toggle_menu.update(cx, |pane, cx| {
                            pane.menu_open = !pane.menu_open;
                            cx.notify();
                        });
                    }),
            )
            .children(create_menu);
        let panel = div()
            .flex()
            .flex_col()
            .size_full()
            .bg(hsla(p.bg_app))
            .on_key_down(cx.listener(Self::on_key))
            .child(header);

        let text = self.editor.read(cx).text().trim().to_owned();
        let problem = BranchName::parse(&text).err();
        let (close, ok, ok_switch) = (cx.entity(), cx.entity(), cx.entity());
        let cancel = Button::new("form-cancel", "Cancel")
            .ghost()
            .on_click(move |_, _, cx| close.update(cx, |this, cx| this.close(cx)));
        let form = match self.form.clone() {
            Form::None => None,
            Form::CreateTag { .. } | Form::ManageTag | Form::DeleteRemoteTag { .. } => {
                Some(self.render_tag_form(cancel, cx))
            }
            Form::Remotes
            | Form::AddRemote
            | Form::EditRemote { .. }
            | Form::RemoveRemote { .. }
            | Form::Combine { .. }
            | Form::DeleteRemoteBranch { .. }
            | Form::StashPreview { .. }
            | Form::Busy(_)
            | Form::Outcome { .. } => Some(self.render_ops_form(cancel, cx)),
            Form::Create { from } => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_3))
                    .child(self.editor.clone())
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(if text.is_empty() {
                                p.ink_faint
                            } else {
                                p.danger
                            }))
                            .child(match problem {
                                Some(problem) if !text.is_empty() => {
                                    name_problem_text(problem).to_owned()
                                }
                                _ => match &from {
                                    Some((label, _)) => format!("From the commit {label} is on."),
                                    None => "From the commit HEAD is on.".to_owned(),
                                },
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(SPACE_2))
                            .pt(px(SPACE_1))
                            .child(
                                Button::new("form-create", "Create")
                                    .disabled(problem.is_some())
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |this, cx| this.submit(false, cx))
                                    }),
                            )
                            .child(
                                Button::new("form-create-switch", "Create and switch")
                                    .primary()
                                    .disabled(problem.is_some())
                                    .on_click(move |_, _, cx| {
                                        ok_switch.update(cx, |this, cx| this.submit(true, cx))
                                    }),
                            )
                            .child(cancel),
                    ),
            ),
            Form::Rename(from) => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_3))
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(format!("Rename {}", from.0)),
                    )
                    .child(self.editor.clone())
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.danger))
                            .child(match problem {
                                Some(problem) if !text.is_empty() => name_problem_text(problem),
                                _ => "",
                            }),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(SPACE_2))
                            .pt(px(SPACE_1))
                            .child(
                                Button::new("form-rename", "Rename")
                                    .primary()
                                    .disabled(problem.is_some())
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |this, cx| this.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    ),
            ),
            Form::Stash { untracked } => {
                let has_changes = match &self.session.read(cx).state.snapshot {
                    Snapshot::Read { disk, .. } => {
                        disk.status.unstaged().next().is_some()
                            || disk.status.staged().next().is_some()
                    }
                    Snapshot::NotRead => false,
                };
                let toggle = cx.entity();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_3))
                        .child(self.message.clone())
                        .child(
                            Checkbox::new(
                                "stash-untracked",
                                if untracked {
                                    CheckState::Checked
                                } else {
                                    CheckState::Unchecked
                                },
                            )
                            .label("Include untracked files")
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |this, cx| {
                                    if let Form::Stash { untracked } = &mut this.form {
                                        *untracked = !*untracked;
                                    }
                                    cx.notify();
                                })
                            }),
                        )
                        .child(
                            div()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_faint))
                                .child(stash_hint(has_changes, untracked)),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(SPACE_2))
                                .pt(px(SPACE_1))
                                .child(
                                    Button::new("form-stash", "Stash changes")
                                        .primary()
                                        .disabled(!has_changes)
                                        .on_click(move |_, _, cx| {
                                            ok.update(cx, |this, cx| this.submit(false, cx))
                                        }),
                                )
                                .child(cancel),
                        ),
                )
            }
            Form::DropStash { label, newest, .. } => Some(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(SPACE_3))
                    .child(
                        div()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink))
                            .child(drop_text(&label, newest)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(SPACE_2))
                            .pt(px(SPACE_1))
                            .child(
                                Button::new("form-drop-stash", "Drop stash")
                                    .danger()
                                    .on_click(move |_, _, cx| {
                                        ok.update(cx, |this, cx| this.submit(false, cx))
                                    }),
                            )
                            .child(cancel),
                    ),
            ),
            Form::Delete { name, force } => {
                let toggle = cx.entity();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_3))
                        .child(
                            div()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink))
                                .child(format!(
                                    "Delete branch {}? Its commits stay in the history if another branch has them. You can undo this.",
                                    name.0
                                )),
                        )
                        .child(
                            Checkbox::new(
                                "form-force",
                                if force {
                                    CheckState::Checked
                                } else {
                                    CheckState::Unchecked
                                },
                            )
                            .label("Delete even if it is not merged")
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |this, cx| {
                                    if let Form::Delete { force, .. } = &mut this.form {
                                        *force = !*force;
                                    }
                                    cx.notify();
                                })
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(SPACE_2))
                                .pt(px(SPACE_1))
                                .child(Button::new("form-delete", "Delete branch").danger().on_click(
                                    move |_, _, cx| ok.update(cx, |this, cx| this.submit(false, cx)),
                                ))
                                .child(cancel),
                        ),
                )
            }
            Form::AddWorktree { create_branch } => {
                let path_ok = validate_worktree_path(self.wt_path.read(cx).text()).is_ok();
                let branch_text = self.wt_branch.read(cx).text().trim().to_owned();
                let branch_problem = BranchName::parse(&branch_text).err();
                let toggle = cx.entity();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_3))
                        .child(self.wt_path.clone())
                        .child(self.wt_branch.clone())
                        .child(
                            Checkbox::new(
                                "wt-create-branch",
                                if create_branch {
                                    CheckState::Checked
                                } else {
                                    CheckState::Unchecked
                                },
                            )
                            .label("Create new branch at HEAD")
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |this, cx| {
                                    if let Form::AddWorktree { create_branch } = &mut this.form {
                                        *create_branch = !*create_branch;
                                    }
                                    cx.notify();
                                })
                            }),
                        )
                        .children(branch_problem.filter(|_| !branch_text.is_empty()).map(
                            |problem| {
                                div()
                                    .text_style(&TEXT_SMALL, cx)
                                    .text_color(hsla(p.danger))
                                    .child(name_problem_text(problem))
                            },
                        ))
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(SPACE_2))
                                .pt(px(SPACE_1))
                                .child(
                                    Button::new("form-wt-add", "Add worktree")
                                        .primary()
                                        .disabled(!path_ok || branch_problem.is_some())
                                        .on_click(move |_, _, cx| {
                                            ok.update(cx, |this, cx| this.submit(false, cx))
                                        }),
                                )
                                .child(cancel),
                        ),
                )
            }
            Form::RemoveWorktree {
                label,
                locked,
                force,
                ..
            } => {
                let toggle = cx.entity();
                Some(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(SPACE_3))
                        .child(
                            div()
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink))
                                .child(if locked {
                                    format!("Remove locked worktree {label}? Uncommitted files inside it will be deleted.")
                                } else {
                                    format!("Remove linked worktree {label}?")
                                }),
                        )
                        .child(
                            Checkbox::new(
                                "wt-force-remove",
                                if force {
                                    CheckState::Checked
                                } else {
                                    CheckState::Unchecked
                                },
                            )
                            .label("Force remove (modified or locked)")
                            .on_click(move |_, _, cx| {
                                toggle.update(cx, |this, cx| {
                                    if let Form::RemoveWorktree { force, .. } = &mut this.form {
                                        *force = !*force;
                                    }
                                    cx.notify();
                                })
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(SPACE_2))
                                .pt(px(SPACE_1))
                                .child(
                                    Button::new("form-wt-remove", "Remove worktree")
                                        .danger()
                                        .on_click(move |_, _, cx| {
                                            ok.update(cx, |this, cx| this.submit(false, cx))
                                        }),
                                )
                                .child(cancel),
                        ),
                )
            }
        };
        let form_title = match &self.form {
            Form::None => "",
            Form::Create { .. } => "New branch",
            Form::Rename(_) => "Rename branch",
            Form::Delete { .. } => "Delete branch",
            Form::CreateTag { .. } => "New tag",
            Form::ManageTag => "Manage tag",
            Form::DeleteRemoteTag { .. } => "Delete remote tag",
            Form::Stash { .. } => "Stash changes",
            Form::DropStash { .. } => "Drop stash",
            Form::AddWorktree { .. } => "Add worktree",
            Form::RemoveWorktree { .. } => "Remove worktree",
            other => Self::ops_title(other),
        };
        let modal = form.map(|form| {
            let backdrop_close = cx.entity();
            let header_close = cx.entity();
            let key_close = cx.entity();
            // An absolute `inset_0` child only fills its parent (the
            // sidebar), so pin the backdrop to the window's origin and size
            // to centre the dialog in the whole app.
            let viewport = window.viewport_size();
            deferred(
                anchored()
                    .position_mode(AnchoredPositionMode::Window)
                    .position(point(px(0.), px(0.)))
                    .child(
                        div()
                            .id("sidebar-form-backdrop")
                            .w(viewport.width)
                            .h(viewport.height)
                            .flex()
                            .items_center()
                            .justify_center()
                            .p(px(SPACE_6))
                            .bg(hsla(Rgba::new(0, 0, 0, 0.45)))
                            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                                backdrop_close.update(cx, |this, cx| this.close(cx));
                            })
                            .child(
                                div()
                                    .id("sidebar-form-dialog")
                                    .occlude()
                                    .flex()
                                    .flex_col()
                                    .w(px(DIALOG))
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
                                            key_close.update(cx, |this, cx| this.close(cx));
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
                                                    .child(form_title),
                                            )
                                            .child(
                                                Button::new("form-dialog-close", "")
                                                    .tooltip("Close dialog")
                                                    .icon(IconName::Close)
                                                    .ghost()
                                                    .compact()
                                                    .on_click(move |_, _, cx| {
                                                        header_close
                                                            .update(cx, |this, cx| this.close(cx));
                                                    }),
                                            ),
                                    )
                                    .child(form),
                            ),
                    ),
            )
        });
        panel
            .child(
                div().flex().flex_1().min_h(px(0.)).py(px(SPACE_2)).child(
                    Sidebar::new(rows, move |action, _, cx| {
                        this.update(cx, |this, cx| this.action(action, cx))
                    })
                    .query(query),
                ),
            )
            .children(modal)
    }
}

fn remove_worktree_form(wt: &WorktreeEntry) -> Form {
    Form::RemoveWorktree {
        path: wt.path.clone(),
        label: wt.name.clone(),
        locked: wt.locked.is_some(),
        // Never pre-select destructive Force removal, even for locked or prunable worktrees.
        force: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn checking_out_a_remote_branch_switches_or_creates_its_local_twin() {
        let oid = Oid::from_hex(&"a".repeat(40)).unwrap();
        let mut refs = RefsSnapshot::default();
        refs.refs
            .insert(RefName("refs/remotes/origin/feat".into()), oid.clone());
        let Some(Event::BranchCreateRequested { name, at, switch }) =
            checkout_remote("origin/feat", &refs)
        else {
            panic!("create expected");
        };
        assert_eq!(name, "feat");
        assert!(switch && at == BranchStart::Commit(oid.clone()));

        refs.refs
            .insert(RefName("refs/heads/feat".into()), oid.clone());
        assert_eq!(
            checkout_remote("origin/feat", &refs),
            Some(Event::BranchSwitchRequested(BranchName("feat".into())))
        );
        assert_eq!(checkout_remote("origin/missing", &refs), None);
    }

    #[test]
    fn remove_worktree_form_always_defaults_force_to_false() {
        for (locked, prunable) in [
            (None, false),
            (Some("usb".into()), false),
            (None, true),
            (Some("usb".into()), true),
        ] {
            let wt = WorktreeEntry {
                path: "/repo-wt".into(),
                name: "repo-wt".into(),
                head: None,
                index: None,
                is_main: false,
                is_current: false,
                locked: locked.clone(),
                prunable,
            };
            let form = remove_worktree_form(&wt);
            assert_eq!(
                form,
                Form::RemoveWorktree {
                    path: "/repo-wt".into(),
                    label: "repo-wt".into(),
                    locked: locked.is_some(),
                    force: false,
                }
            );
        }
    }

    #[test]
    fn the_local_name_drops_the_remote() {
        assert_eq!(local_name_of("origin/main"), "main");
        assert_eq!(local_name_of("origin/feature/x"), "feature/x");
        assert_eq!(local_name_of("lonely"), "lonely");
    }

    #[test]
    fn a_ref_is_named_without_its_namespace() {
        assert_eq!(short_ref_name("refs/heads/feat/x"), "feat/x");
        assert_eq!(short_ref_name("refs/remotes/origin/main"), "origin/main");
        assert_eq!(short_ref_name("refs/tags/v1"), "v1");
        assert_eq!(short_ref_name("HEAD"), "HEAD");
    }

    #[test]
    fn every_name_problem_has_words() {
        for problem in [
            NameProblem::Empty,
            NameProblem::Reserved,
            NameProblem::LeadingDash,
            NameProblem::BadSlash,
            NameProblem::BadDot,
            NameProblem::BadAt,
            NameProblem::BadCharacter,
        ] {
            assert!(!name_problem_text(problem).is_empty());
        }
    }

    #[test]
    fn the_words_match_what_the_core_refuses() {
        for (text, problem) in [
            ("", NameProblem::Empty),
            ("HEAD", NameProblem::Reserved),
            ("-x", NameProblem::LeadingDash),
            ("a//b", NameProblem::BadSlash),
            ("a..b", NameProblem::BadDot),
            ("a@{b", NameProblem::BadAt),
            ("a b", NameProblem::BadCharacter),
        ] {
            assert_eq!(BranchName::parse(text).err(), Some(problem), "{text:?}");
        }
    }
}
