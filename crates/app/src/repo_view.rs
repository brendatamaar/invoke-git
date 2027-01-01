//! What one repo tab shows: the summary header with the Changes and History
//! switch, then either the status tree beside the diff of the selected file
//! (with staging of files, hunks and lines) or the commit graph. The state it
//! renders belongs to the `RepoSession`; this view remembers which file is
//! selected, which folders are folded, and the files still to stage.

use std::collections::{HashSet, VecDeque};
use std::path::PathBuf;
use std::rc::Rc;

use gpui::{
    AppContext, Context, ElementId, Entity, EventEmitter, FontWeight, InteractiveElement,
    IntoElement, MouseButton, NavigationDirection, ParentElement, Render, Role, SharedString,
    StatefulInteractiveElement, Styled, Window, anchored, deferred, div, px,
};
use invoke_core::{
    Action, BranchName, DEFAULT_DIRECT_PUSH_MAX_COMMITS, Event, Expect, FileChange, Notice, OpId,
    PatchBasis, Phase, PushReviewContext, ReadId, RebasePause, RebaseState, Refusal, RepoPath,
    ReviewReason, Snapshot, StatusSnapshot, Tracking, parse_protected_branches, review_required,
};
use tokens::{
    DIALOG, RADIUS_LG, RADIUS_MD, RADIUS_SM, ROW_LIST, SIDEBAR, SPACE_1, SPACE_2, SPACE_3, SPACE_4,
    SPACE_6, SPACE_8, TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_CODE_SMALL, TEXT_SMALL, TOOLBAR,
};
use ui::convert::hsla;
use ui::{
    Banner, BannerKind, Button, DiffContent, DiffEvent, DiffView, EditorEvent, Icon, IconName,
    Pill, ResizeEdge, ResizeHandle, Section, Segmented, StatusTree, StatusViewMode, Summary,
    TextEditor, TextStyleExt, ThemeExt, TreeAction, TreeRow, compact_tree_rows, diff_view,
    file_rows, focus, menu_label, menu_surface,
};

use crate::branch_panel::{BranchPanel, BranchPanelEvent};
use crate::command_palette::{PaletteAction, PaletteItem};
use crate::commit_box::{CommitBox, CommitSucceeded};
use crate::commit_pane::{InspectFile, StartRebase};
use crate::conflict_view::ConflictPane;
use crate::diff_load::{self, Loaded};
use crate::discard::{self, Confirm, What};
use crate::file_insights::{FileInsights, FileInsightsEvent, FileMode, FileVersion};
use crate::file_menu::{Close, FileTarget, Report, file_menu_items};
use crate::history_view::{HistoryPane, HistoryUiEvent};
use crate::linger::Linger;
use crate::nav_history::{NavHistory, NavTarget};
use crate::notes_db::{self, NotesDb};
use crate::notice::{self, Tone};
use crate::pr_view::PrPane;
use crate::rebase_view::{RebaseView, RebaseViewEvent, origin_label, paused_heading};
use crate::reflog_pane::ReflogPane;
use crate::review_view::{ReviewEvent, ReviewPane};
use crate::session::RepoSession;
use crate::staging::{self, Part};
use crate::sync;
use crate::sync_view::{SyncButtons, SyncEvent, SyncStrip};
use shell::file_ops::PatchSource;

/// Resizable sidebar bounds from `docs/design/tokens.json` (`200..=360px`).
const SIDEBAR_MIN: f32 = SIDEBAR - SPACE_8 - SPACE_2;
const SIDEBAR_MAX: f32 = SIDEBAR + 3.0 * SPACE_8 + SPACE_6;

/// The changed-file tree is a little wider than the repository sidebar.
const CHANGES_W: f32 = SIDEBAR + 2.0 * SPACE_8;
const CHANGES_MIN: f32 = SIDEBAR - SPACE_4;
const CHANGES_MAX: f32 = DIALOG;

/// How long a success banner stays while the pointer is not on it.
const SUCCESS_TTL: std::time::Duration = std::time::Duration::from_secs(5);

/// What the success banner says. It leaves on its own after `SUCCESS_TTL`;
/// warnings, errors and questions stay until answered or dismissed.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Success {
    /// A commit was made on Changes; the banner offers the review.
    Committed,
    /// A network operation finished ("Pushed to origin/main").
    Finished(String),
}

/// An error, cancel or refusal: shown until the user dismisses it. A failed
/// read lasts only while it is true, and a rejected push is the sync strip's.
fn stays_until_dismissed(notice: &Notice) -> bool {
    !matches!(
        notice,
        Notice::ReadFailed { .. } | Notice::PushRejected { .. }
    ) && notice::message(notice).is_some()
}

/// How a diff load shows its result.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Load {
    /// A file just chosen: shown from the top as soon as it is read, with
    /// the syntax colours following.
    Chosen,
    /// The same file read again after a change on disk: the diff on screen
    /// stays, scroll included, until the new one is ready with its colours.
    Refresh,
    /// The selected file moved between staged and unstaged: like `Refresh`,
    /// but the new diff starts from the top.
    Moved,
}

/// Destinations within a repository tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Changes,
    History,
    Reflog,
    /// Pull requests (GitHub) & merge requests (GitLab) (P9).
    PullRequests,
    /// The pre-push review, opened by the Push button.
    Review,
    /// The resolver of a paused merge, rebase, cherry-pick or revert (task 23).
    Conflicts,
    /// Interactive rebase editor and paused-rebase controls (P4b).
    Rebase,
    FileInsights,
}

/// Files to stage or unstage one after another. Each stage is built from a
/// fresh read and carries the index id it expects, so the next one waits for
/// the previous to finish and for the repo to be read again.
enum Bulk {
    Idle,
    /// A request was handed to the core; waiting for the session to settle.
    Running,
}

enum QueuedFile {
    Toggle(Section, RepoPath),
    Discard(Box<Event>),
}

/// Events emitted upward from a repo tab to `Workspace` (P10).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RepoViewEvent {
    OpenRepo(PathBuf),
}

pub struct RepoView {
    pub session: Entity<RepoSession>,
    page: Page,
    nav: NavHistory<NavTarget>,
    last_main: Page,
    changes_filter: Entity<TextEditor>,
    saved_ui: Option<crate::persist::WorktreeUi>,
    /// The success banner on screen, if any.
    success: Option<Success>,
    /// The pointer is on the success banner: it stays until it leaves.
    success_hovered: bool,
    /// Takes the success banner away when it fires; dropped to keep it.
    success_timer: Option<gpui::Task<()>>,
    notice_details: bool,
    named_op: Option<(OpId, String)>,
    /// The error or refusal on screen, with the operation's name; it stays
    /// until dismissed, whatever finishes after it.
    stuck: Option<(Notice, Option<String>)>,
    /// The core's notice when the session last moved, to see a new one.
    seen_notice: Option<Notice>,
    /// Reads failing, once it has lasted: one read can land while another
    /// process rewrites a file and fail; the next one fixes it.
    read_failed: Linger,
    /// Last `Notice::ReadFailed` while reads stay failing, kept separate from
    /// `stuck` so an unread refusal never hides a lasting read failure (P20 C3).
    read_failed_notice: Option<Notice>,
    read_failed_details: bool,
    /// The running network operation and what to say when it succeeds.
    finishing_op: Option<(OpId, String)>,
    tab_visible: bool,
    history: Entity<HistoryPane>,
    reflog: Entity<ReflogPane>,
    pull_requests: Entity<PrPane>,
    file_insights: Entity<FileInsights>,
    commit: Entity<CommitBox>,
    branches: Entity<BranchPanel>,
    /// B7: the header "Repo" menu (identity, forge, quick tools).
    repo_menu: Entity<crate::repo_settings::RepoMenu>,
    sync_buttons: Entity<SyncButtons>,
    sync_strip: Entity<SyncStrip>,
    review: Entity<ReviewPane>,
    pending_review_reason: Option<ReviewReason>,
    conflicts: Entity<ConflictPane>,
    rebase: Entity<RebaseView>,
    /// An operation was paused the last time the session moved.
    was_paused: bool,
    /// The paused operation was an interactive rebase `edit` pause (no conflicts).
    was_rebase_edit: bool,
    diff: Entity<DiffView>,
    selected: Option<(Section, RepoPath)>,
    collapsed: HashSet<(Section, String)>,
    queue: VecDeque<QueuedFile>,
    /// A discard waiting for the user's yes, or being prepared for it.
    /// Not tied to `request`, which every watcher read bumps.
    confirm: discard::Confirmation,
    bulk: Bulk,
    /// Something the app itself has to say (a file that cannot be staged).
    local_notice: Option<String>,
    /// The file context menu on screen: its file and where it opened.
    file_menu: Option<(Section, String, gpui::Point<gpui::Pixels>)>,
    /// The read the list was last reconciled with.
    last_read: Option<ReadId>,
    /// Numbers each diff request; an answer for an older one is dropped.
    request: u64,
    sidebar_w: f32,
    changes_w: f32,
    sidebar_collapsed: bool,
    status_mode: StatusViewMode,
}

fn has(status: &StatusSnapshot, section: Section, path: &RepoPath) -> bool {
    status.entries.iter().any(|entry| {
        entry.path == *path
            && match section {
                Section::Staged => entry.staged.is_some(),
                Section::Unstaged => entry.unstaged.is_some(),
            }
    })
}

/// Every file of `section` at or below `dir` (all of them when `dir` is
/// `None`).
fn files_of(status: &StatusSnapshot, section: Section, dir: Option<&str>) -> Vec<RepoPath> {
    let entries: Vec<&RepoPath> = match section {
        Section::Staged => status.staged().map(|(p, _)| p).collect(),
        Section::Unstaged => status.unstaged().map(|(p, _)| p).collect(),
    };
    entries
        .into_iter()
        .filter(|path| match dir {
            Some(dir) => path.0.starts_with(&format!("{dir}/")),
            None => true,
        })
        .cloned()
        .collect()
}

impl EventEmitter<RepoViewEvent> for RepoView {}

impl RepoView {
    fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.go(page, true, cx);
    }

    /// What `page` is right now, for the navigation history.
    fn target_of(&self, page: Page, cx: &gpui::App) -> NavTarget {
        match page {
            Page::Changes => NavTarget::Changes,
            Page::History => NavTarget::History,
            Page::Reflog => NavTarget::Reflog,
            Page::PullRequests => NavTarget::PullRequests {
                creating: self.pull_requests.read(cx).is_creating(),
            },
            Page::Review => NavTarget::Review,
            Page::Conflicts => NavTarget::Conflicts,
            Page::Rebase => NavTarget::Rebase,
            Page::FileInsights => match self.file_insights.read(cx).current() {
                Some((file, mode)) => NavTarget::FileInsights {
                    path: file.path.clone(),
                    revision: file.revision.clone(),
                    mode,
                },
                None => NavTarget::Changes,
            },
        }
    }

    pub fn can_nav_back(&self) -> bool {
        self.nav.can_back()
    }

    pub fn can_nav_forward(&self) -> bool {
        self.nav.can_forward()
    }

    pub fn nav_back(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.nav.back().cloned() {
            self.apply_target(target, cx);
        }
    }

    pub fn nav_forward(&mut self, cx: &mut Context<Self>) {
        if let Some(target) = self.nav.forward().cloned() {
            self.apply_target(target, cx);
        }
    }

    /// Goes to a history entry without recording a new visit.
    fn apply_target(&mut self, target: NavTarget, cx: &mut Context<Self>) {
        match target {
            NavTarget::Changes => self.go(Page::Changes, false, cx),
            NavTarget::History => self.go(Page::History, false, cx),
            NavTarget::Reflog => self.go(Page::Reflog, false, cx),
            NavTarget::Review => self.go(Page::Review, false, cx),
            NavTarget::Conflicts => self.go(Page::Conflicts, false, cx),
            NavTarget::Rebase => self.go(Page::Rebase, false, cx),
            NavTarget::PullRequests { creating } => {
                self.go(Page::PullRequests, false, cx);
                if creating {
                    self.pull_requests.update(cx, |prs, cx| prs.open_create(cx));
                }
            }
            NavTarget::FileInsights {
                path,
                revision,
                mode,
            } => {
                self.file_insights.update(cx, |insights, cx| {
                    insights.open(FileVersion { path, revision }, mode, cx)
                });
                self.go(Page::FileInsights, false, cx);
            }
        }
    }

    fn go(&mut self, page: Page, record: bool, cx: &mut Context<Self>) {
        if self.page == Page::Review && page != Page::Review {
            self.review.update(cx, |review, _| review.close());
        }
        if self.page == Page::PullRequests && page != Page::PullRequests {
            self.pull_requests.update(cx, |prs, _| prs.close());
        }
        if self.page == Page::FileInsights && page != Page::FileInsights {
            self.file_insights
                .update(cx, |insights, _| insights.close());
        }
        self.page = page;
        if self.success == Some(Success::Committed) {
            self.clear_success();
        }
        if matches!(page, Page::Changes | Page::History) && self.last_main != page {
            self.last_main = page;
            self.save_ui(cx);
        }
        self.sync_visibility(cx);
        if page == Page::Review {
            let reason = self.pending_review_reason.take();
            self.review
                .update(cx, |review, cx| review.open_with_reason(reason, cx));
        }
        if page == Page::PullRequests {
            self.pull_requests.update(cx, |prs, cx| prs.open(cx));
        }
        if page == Page::History {
            self.history
                .update(cx, |history, cx| history.ensure_started(cx));
        }
        if record {
            let target = self.target_of(page, cx);
            self.nav.visit(target);
        }
        cx.notify();
    }

    pub fn set_tab_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.tab_visible = visible;
        self.sync_visibility(cx);
        if visible && self.page == Page::History {
            self.history
                .update(cx, |history, cx| history.ensure_started(cx));
        }
    }

    fn sync_visibility(&self, cx: &mut Context<Self>) {
        let history_visible = self.tab_visible && self.page == Page::History;
        self.history
            .update(cx, |history, cx| history.set_visible(history_visible, cx));
        let reflog_visible = self.tab_visible && self.page == Page::Reflog;
        self.reflog
            .update(cx, |reflog, cx| reflog.set_visible(reflog_visible, cx));
    }

    pub fn open_working_tree(&mut self, cx: &mut Context<Self>) {
        self.show(Page::Changes, cx);
    }

    pub fn open_history(&mut self, cx: &mut Context<Self>) {
        self.show(Page::History, cx);
    }

    pub fn open_pull_requests(&mut self, cx: &mut Context<Self>) {
        self.show(Page::PullRequests, cx);
    }

    pub fn open_reflog(&mut self, cx: &mut Context<Self>) {
        self.show(Page::Reflog, cx);
    }

    pub fn open_review(&mut self, cx: &mut Context<Self>) {
        self.open_review_with_reason(None, cx);
    }

    pub fn open_review_with_reason(
        &mut self,
        reason: Option<ReviewReason>,
        cx: &mut Context<Self>,
    ) {
        self.pending_review_reason = reason;
        self.show(Page::Review, cx);
    }

    /// Attempts to push directly, automatically routing to the Review screen
    /// with a reason when safety rules require review (force push, unresolved
    /// to-do notes, protected branch, etc.).
    pub fn push_direct(&mut self, explicit: bool, cx: &mut Context<Self>) {
        let (plan, repo_key) = {
            let session = self.session.read(cx);
            if session.state.ops.running.is_some() {
                return;
            }
            let Some(plan) = sync::plan(&session.state) else {
                return;
            };
            if !plan.can_push() {
                return;
            }
            (plan, notes_db::repo_key(&session.discovered.paths.workdir))
        };
        let Some(local_branch) = plan.local.clone() else {
            return;
        };
        let Some(target) = plan.push_target() else {
            return;
        };
        let publishes = plan.publishes() || matches!(plan.tracking, Some(Tracking::Gone));
        let ahead = plan.ahead();
        let behind = plan.behind();

        let settings = crate::settings_view::current(cx);
        let protected = parse_protected_branches(&settings.protected_branches);
        let sync_ctx = PushReviewContext {
            target_branch: &target.branch.0,
            force_with_lease: false,
            publishes,
            ahead,
            behind,
            unresolved_todos: Some(0),
            protected_branches: &protected,
            max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
        };
        if let Some(reason) = review_required(settings.review_before_push, explicit, &sync_ctx) {
            self.open_review_with_reason(Some(reason), cx);
            return;
        }

        // Check unresolved to-do notes in SQLite off the UI thread before pushing.
        let db = NotesDb::global();
        let branch_name = local_branch.0.clone();
        let read = cx.background_executor().spawn(async move {
            db.notes(&repo_key).ok().map(|notes| {
                notes
                    .iter()
                    .filter(|note| note.branch == branch_name && note.todo && !note.resolved)
                    .count()
            })
        });
        cx.spawn(async move |this, cx| {
            let unresolved_todos = read.await;
            let _ = this.update(cx, |this, cx| {
                let session = this.session.read(cx);
                if session.state.ops.running.is_some() {
                    return;
                }
                let Some(plan) = sync::plan(&session.state) else {
                    return;
                };
                if !plan.can_push()
                    || plan.local.as_ref() != Some(&local_branch)
                    || plan.push_target().as_ref() != Some(&target)
                {
                    return;
                }
                let publishes = plan.publishes() || matches!(plan.tracking, Some(Tracking::Gone));
                let settings = crate::settings_view::current(cx);
                let protected = parse_protected_branches(&settings.protected_branches);
                let ctx = PushReviewContext {
                    target_branch: &target.branch.0,
                    force_with_lease: false,
                    publishes,
                    ahead: plan.ahead(),
                    behind: plan.behind(),
                    unresolved_todos,
                    protected_branches: &protected,
                    max_direct_commits: DEFAULT_DIRECT_PUSH_MAX_COMMITS,
                };
                if let Some(reason) = review_required(settings.review_before_push, explicit, &ctx) {
                    this.open_review_with_reason(Some(reason), cx);
                } else if let Some(event) = plan.push(false) {
                    this.session
                        .update(cx, |session, cx| session.deliver(event, cx));
                }
            });
        })
        .detach();
    }

    pub fn toggle_sidebar(&mut self, cx: &mut Context<Self>) {
        self.sidebar_collapsed = !self.sidebar_collapsed;
        cx.notify();
    }

    pub fn find_in_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match self.page {
            Page::Changes => self
                .changes_filter
                .update(cx, |filter, cx| filter.focus(window, cx)),
            Page::History => self.toggle_search(window, cx),
            Page::PullRequests => self
                .pull_requests
                .update(cx, |pane, cx| pane.focus_search(window, cx)),
            _ => {}
        }
    }

    pub fn toggle_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.page != Page::History {
            self.show(Page::History, cx);
        }
        self.history
            .update(cx, |history, cx| history.focus_search(window, cx));
        cx.notify();
    }

    /// Ctrl+H or the branch in the header: History, scrolled to `HEAD`.
    pub fn jump_to_head(&mut self, cx: &mut Context<Self>) {
        if self.page != Page::History {
            self.show(Page::History, cx);
        }
        self.history
            .update(cx, |history, cx| history.jump_to_head(cx));
        cx.notify();
    }

    pub fn open_new_branch(&mut self, cx: &mut Context<Self>) {
        self.branches
            .update(cx, |branches, cx| branches.open_create_branch(cx));
    }

    pub fn open_stash(&mut self, cx: &mut Context<Self>) {
        self.branches
            .update(cx, |branches, cx| branches.open_stash(cx));
    }

    pub fn open_new_tag(&mut self, cx: &mut Context<Self>) {
        self.branches
            .update(cx, |branches, cx| branches.open_create_tag(cx));
    }

    pub fn switch_branch(&mut self, name: String, cx: &mut Context<Self>) {
        self.deliver(Event::BranchSwitchRequested(BranchName(name)), cx);
    }

    pub fn trigger_fetch(&mut self, cx: &mut Context<Self>) {
        if let Some(event) = sync::plan(&self.session.read(cx).state).and_then(|plan| plan.fetch())
        {
            self.deliver(event, cx);
        }
    }

    pub fn trigger_pull(&mut self, cx: &mut Context<Self>) {
        let mode = crate::persist::pull_mode();
        let events = sync::plan(&self.session.read(cx).state)
            .map(|plan| plan.pull(mode))
            .unwrap_or_default();
        for event in events {
            self.deliver(event, cx);
        }
    }

    pub fn trigger_undo(&mut self, cx: &mut Context<Self>) {
        self.undo(cx);
    }

    /// Context-aware commands for the active repository (branches, views, git ops).
    pub fn palette_items(&self, cx: &gpui::App) -> Vec<PaletteItem> {
        let mut items = vec![
            PaletteItem {
                title: "Changes".into(),
                subtitle: Some("View".into()),
                shortcut: None,
                icon: IconName::Changes,
                action: PaletteAction::ShowWorkingTree,
            },
            PaletteItem {
                title: "Commit history".into(),
                subtitle: Some("View".into()),
                shortcut: None,
                icon: IconName::History,
                action: PaletteAction::ShowHistory,
            },
            PaletteItem {
                title: "Search commits".into(),
                subtitle: Some("History".into()),
                shortcut: Some("Ctrl+F".into()),
                icon: IconName::Search,
                action: PaletteAction::ToggleSearch,
            },
            PaletteItem {
                title: "Jump to HEAD".into(),
                subtitle: Some("History".into()),
                shortcut: Some("Ctrl+H".into()),
                icon: IconName::Target,
                action: PaletteAction::JumpToHead,
            },
            PaletteItem {
                title: "Pull requests".into(),
                subtitle: Some("View".into()),
                shortcut: None,
                icon: IconName::PullRequest,
                action: PaletteAction::ShowPullRequests,
            },
            PaletteItem {
                title: "Reflog (recovery)".into(),
                subtitle: Some("Tools".into()),
                shortcut: None,
                icon: IconName::History,
                action: PaletteAction::ShowReflog,
            },
            PaletteItem {
                title: "Fetch".into(),
                subtitle: Some("Git".into()),
                shortcut: None,
                icon: IconName::Fetch,
                action: PaletteAction::Fetch,
            },
            PaletteItem {
                title: "Pull".into(),
                subtitle: Some("Git".into()),
                shortcut: None,
                icon: IconName::Pull,
                action: PaletteAction::Pull,
            },
            PaletteItem {
                title: "Review & push".into(),
                subtitle: Some("Git".into()),
                shortcut: None,
                icon: IconName::Push,
                action: PaletteAction::ReviewAndPush,
            },
            PaletteItem {
                title: "Push now".into(),
                subtitle: Some("Push directly when safe; opens review for risky pushes".into()),
                shortcut: Some("Ctrl+Shift+P".into()),
                icon: IconName::Push,
                action: PaletteAction::PushNow,
            },
            PaletteItem {
                title: "New branch…".into(),
                subtitle: Some("Branch".into()),
                shortcut: None,
                icon: IconName::Branch,
                action: PaletteAction::NewBranch,
            },
            PaletteItem {
                title: "Stash changes…".into(),
                subtitle: Some("Git".into()),
                shortcut: None,
                icon: IconName::Stash,
                action: PaletteAction::StashChanges,
            },
            PaletteItem {
                title: "New tag…".into(),
                subtitle: Some("Tag".into()),
                shortcut: None,
                icon: IconName::Tag,
                action: PaletteAction::NewTag,
            },
            PaletteItem {
                title: "Reset layout".into(),
                subtitle: Some("Restore default panel widths".into()),
                shortcut: None,
                icon: IconName::PanelLeft,
                action: PaletteAction::ResetLayout,
            },
        ];
        let session = self.session.read(cx);
        let sync_plan = sync::plan(&session.state);
        items.retain(|item| {
            (item.action != PaletteAction::Fetch
                || sync_plan.as_ref().is_some_and(sync::Plan::can_fetch))
                && (item.action != PaletteAction::Pull
                    || sync_plan.as_ref().is_some_and(sync::Plan::can_pull))
                && (item.action != PaletteAction::ReviewAndPush
                    || sync_plan.as_ref().is_some_and(sync::Plan::can_push))
                && (item.action != PaletteAction::PushNow
                    || sync_plan.as_ref().is_some_and(sync::Plan::can_push))
        });
        if let Ok(entry) = session.state.undo.top() {
            items.push(PaletteItem {
                title: format!("Undo: {}", entry.point.label).into(),
                subtitle: Some("Git".into()),
                shortcut: Some("Ctrl+Z".into()),
                icon: IconName::Undo,
                action: PaletteAction::Undo,
            });
        }
        if let Snapshot::Read { disk, .. } = &session.state.snapshot {
            let current = match &disk.head {
                invoke_core::Head::Branch { name, .. } | invoke_core::Head::Unborn(name) => {
                    Some(name.0.as_str())
                }
                invoke_core::Head::Detached(_) => None,
            };
            for ref_name in disk.refs.refs.keys() {
                if let Some(branch) = ref_name.0.strip_prefix("refs/heads/")
                    && Some(branch) != current
                {
                    items.push(PaletteItem {
                        title: format!("Switch branch: {branch}").into(),
                        subtitle: Some("Branch".into()),
                        shortcut: None,
                        icon: IconName::Branch,
                        action: PaletteAction::SwitchBranch(branch.to_owned()),
                    });
                }
            }
        }
        items
    }

    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let diff = cx.new(|_| {
            DiffView::new()
                .with_file_insights()
                .with_layout(ui::diff_rows::Layout::Unified)
                .with_around(ui::Around::WholeFile)
        });
        let history = cx.new(|cx| HistoryPane::new(session.clone(), cx));
        let workdir = &session.read(cx).discovered.paths.workdir;
        let saved_ui = crate::persist::load_worktree_ui(workdir);
        let last_main = if saved_ui.as_ref().is_some_and(|state| state.history) {
            Page::History
        } else {
            Page::Changes
        };
        if let Some(state) = &saved_ui {
            history.update(cx, |history, cx| {
                history.set_detail_width(state.details, cx)
            });
        }
        let changes_filter = cx.new(|cx| {
            TextEditor::new("Filter files…", 1, cx)
                .single_line()
                .leading_icon(IconName::Search)
                .subtle()
        });
        cx.subscribe(&changes_filter, |_, _, _: &EditorEvent, cx| cx.notify())
            .detach();
        let reflog = cx.new(|cx| ReflogPane::new(session.clone(), cx));
        let pull_requests = cx.new(|cx| PrPane::new(session.clone(), cx));
        let reader = session.read(cx).blame.clone();
        let file_insights = cx.new(|_| FileInsights::new(reader));
        let commit = cx.new(|cx| CommitBox::new(session.clone(), cx));
        if let Some(state) = &saved_ui {
            commit.update(cx, |commit, cx| commit.set_draft(&state.draft, cx));
        }
        cx.observe(&commit, |this, _, cx| this.save_ui(cx)).detach();
        cx.subscribe(&commit, |this, _, _: &CommitSucceeded, cx| {
            if this.page == Page::Changes {
                this.show_success(Success::Committed, cx);
            }
            cx.notify();
        })
        .detach();
        let branches = cx.new(|cx| BranchPanel::new(session.clone(), cx));
        let repo_menu = cx.new(|cx| crate::repo_settings::RepoMenu::new(session.clone(), cx));
        let sync_buttons = cx.new(|cx| SyncButtons::new(session.clone(), cx));
        let sync_strip = cx.new(|cx| SyncStrip::new(session.clone(), cx));
        let review = cx.new(|cx| ReviewPane::new(session.clone(), cx));
        let conflicts = cx.new(|cx| ConflictPane::new(session.clone(), cx));
        let rebase = cx.new(|cx| RebaseView::new(session.clone(), cx));
        cx.subscribe(&review, |this, _, event: &ReviewEvent, cx| match event {
            ReviewEvent::CreatePr => {
                this.page = Page::PullRequests;
                this.review.update(cx, |review, _| review.close());
                this.sync_visibility(cx);
                this.pull_requests.update(cx, |prs, cx| prs.open_create(cx));
                this.nav.visit(NavTarget::PullRequests { creating: true });
                cx.notify();
            }
        })
        .detach();
        cx.subscribe(
            &branches,
            |_, _, event: &BranchPanelEvent, cx| match event {
                BranchPanelEvent::OpenWorktree(path) => {
                    cx.emit(RepoViewEvent::OpenRepo(path.clone()));
                }
            },
        )
        .detach();
        cx.subscribe(
            &rebase,
            |this, _, event: &RebaseViewEvent, cx| match event {
                RebaseViewEvent::BackToHistory => this.show(Page::History, cx),
                RebaseViewEvent::OpenChanges => this.open_working_tree(cx),
                RebaseViewEvent::OpenConflicts => this.show(Page::Conflicts, cx),
            },
        )
        .detach();
        cx.subscribe(
            &sync_buttons,
            |this, _, event: &SyncEvent, cx| match event {
                SyncEvent::Review => this.open_review(cx),
                SyncEvent::PushDirect { explicit } => this.push_direct(*explicit, cx),
            },
        )
        .detach();
        cx.observe(&session, |this, _, cx| this.session_changed(cx))
            .detach();
        cx.subscribe(&diff, |this, _, event: &DiffEvent, cx| {
            this.diff_event(event, cx)
        })
        .detach();
        cx.subscribe(&history, |this, _, event: &InspectFile, cx| {
            this.inspect_file(event.0.clone(), event.1, cx);
        })
        .detach();
        cx.subscribe(&history, |this, _, event: &StartRebase, cx| {
            this.rebase
                .update(cx, |rebase, cx| rebase.open(event.0.clone(), cx));
            this.show(Page::Rebase, cx);
        })
        .detach();
        cx.subscribe(
            &history,
            |this, _, event: &HistoryUiEvent, cx| match event {
                HistoryUiEvent::Changes => this.open_working_tree(cx),
                HistoryUiEvent::Recovery => this.open_reflog(cx),
                HistoryUiEvent::LayoutChanged => this.save_ui(cx),
                HistoryUiEvent::CreateBranchAt(oid) => {
                    this.sidebar_collapsed = false;
                    this.branches.update(cx, |branches, cx| {
                        branches.open_create_branch_at(oid.clone(), cx)
                    });
                    cx.notify();
                }
                HistoryUiEvent::CreateTagAt(oid) => {
                    this.sidebar_collapsed = false;
                    this.branches.update(cx, |branches, cx| {
                        branches.open_create_tag_at(oid.clone(), cx)
                    });
                    cx.notify();
                }
            },
        )
        .detach();
        cx.subscribe(
            &file_insights,
            |this, _, event: &FileInsightsEvent, cx| match event {
                FileInsightsEvent::Commit(id) => {
                    this.show(Page::History, cx);
                    this.history
                        .update(cx, |history, cx| history.open_commit(*id, cx));
                }
            },
        )
        .detach();
        Self {
            session,
            page: last_main,
            nav: {
                let mut nav = NavHistory::new();
                nav.visit(match last_main {
                    Page::History => NavTarget::History,
                    _ => NavTarget::Changes,
                });
                nav
            },
            last_main,
            changes_filter,
            saved_ui: saved_ui.clone(),
            success: None,
            success_hovered: false,
            success_timer: None,
            notice_details: false,
            named_op: None,
            stuck: None,
            seen_notice: None,
            read_failed: Linger::default(),
            read_failed_notice: None,
            read_failed_details: false,
            finishing_op: None,
            tab_visible: false,
            history,
            reflog,
            pull_requests,
            file_insights,
            commit,
            branches,
            repo_menu,
            sync_buttons,
            sync_strip,
            review,
            pending_review_reason: None,
            conflicts,
            rebase,
            was_paused: false,
            was_rebase_edit: false,
            diff,
            selected: None,
            collapsed: HashSet::new(),
            queue: VecDeque::new(),
            confirm: discard::Confirmation::default(),
            bulk: Bulk::Idle,
            local_notice: None,
            file_menu: None,
            last_read: None,
            request: 0,
            sidebar_w: saved_ui.as_ref().map_or(SIDEBAR, |state| {
                state.sidebar.clamp(SIDEBAR_MIN, SIDEBAR_MAX)
            }),
            changes_w: saved_ui.as_ref().map_or(CHANGES_W, |state| {
                state.changes.clamp(CHANGES_MIN, CHANGES_MAX)
            }),
            sidebar_collapsed: false,
            status_mode: StatusViewMode::default(),
        }
    }

    fn save_ui(&mut self, cx: &Context<Self>) {
        let state = crate::persist::WorktreeUi {
            history: self.last_main == Page::History,
            sidebar: self.sidebar_w,
            changes: self.changes_w,
            details: self.history.read(cx).detail_width(),
            draft: self.commit.read(cx).draft(cx),
        };
        if self.saved_ui.as_ref() != Some(&state) {
            self.saved_ui = Some(state.clone());
            let workdir = self.session.read(cx).discovered.paths.workdir.clone();
            crate::persist::save_worktree_ui(workdir, state, cx);
        }
    }

    pub fn reset_layout(&mut self, cx: &mut Context<Self>) {
        self.sidebar_w = SIDEBAR;
        self.changes_w = CHANGES_W;
        self.history
            .update(cx, |history, cx| history.reset_layout(cx));
        self.save_ui(cx);
        cx.notify();
    }

    /// Closes the topmost open menu, dropdown, or dialog in this repo tab.
    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.repo_menu.update(cx, |m, cx| m.dismiss_overlay(cx)) {
            return true;
        }
        if self.rebase.update(cx, |r, cx| r.dismiss_overlay(cx)) {
            return true;
        }
        if self.file_menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.sync_buttons.update(cx, |s, cx| s.dismiss_overlay(cx)) {
            return true;
        }
        if self.branches.update(cx, |b, cx| b.dismiss_overlay(cx)) {
            return true;
        }
        self.history.update(cx, |h, cx| h.dismiss_overlay(cx))
    }

    fn filtered_status(&self, mut status: StatusSnapshot, cx: &gpui::App) -> StatusSnapshot {
        let needle = self.changes_filter.read(cx).text().trim().to_lowercase();
        if !needle.is_empty() {
            status
                .entries
                .retain(|entry| crate::file_filter::path_matches(&entry.path.0, &needle));
        }
        status
    }

    fn inspect_file(&mut self, file: FileVersion, mode: FileMode, cx: &mut Context<Self>) {
        self.file_insights
            .update(cx, |insights, cx| insights.open(file, mode, cx));
        self.show(Page::FileInsights, cx);
    }

    fn inspect_change(&mut self, mode: FileMode, cx: &mut Context<Self>) {
        let Some((section, path)) = self.selected.clone() else {
            return;
        };
        let deleted = self.status(cx).is_some_and(|status| {
            status.entries.iter().any(|entry| {
                entry.path == path
                    && (entry.unstaged == Some(FileChange::Deleted)
                        || (section == Section::Staged
                            && entry.staged == Some(FileChange::Deleted)))
            })
        });
        self.inspect_file(
            FileVersion {
                path: path.0,
                revision: deleted.then(|| "HEAD".to_owned()),
            },
            mode,
            cx,
        );
    }

    fn status(&self, cx: &Context<Self>) -> Option<StatusSnapshot> {
        match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => Some(disk.status.clone()),
            Snapshot::NotRead => None,
        }
    }

    /// Nothing running or waiting, and the newest read has landed.
    fn settled(&self, cx: &Context<Self>) -> bool {
        let state = &self.session.read(cx).state;
        state.ops.running.is_none() && state.ops.queued.is_empty() && state.fresh_disk().is_some()
    }

    /// Something of the app's own (a bulk action or the file queue) is still
    /// to be sent to the core.
    fn files_waiting(&self) -> bool {
        !matches!(self.bulk, Bulk::Idle) || !self.queue.is_empty()
    }

    /// What `HEAD` and the index were when the diff on screen was read.
    fn diff_expects(&self, cx: &Context<Self>) -> Option<Expect> {
        let data = self.diff.read(cx).data()?;
        data.inputs.as_ref().map(staging::expected)
    }

    /// The diff on screen is of the index a discard would run on: nothing of
    /// ours (core or file queue) is running or waiting, and the newest read
    /// has the diff's index (F1 `A4`). `HEAD` is no side of that diff.
    fn diff_is_current(&self, cx: &Context<Self>) -> bool {
        !self.files_waiting()
            && self.diff_expects(cx).is_some_and(|based_on| {
                let state = &self.session.read(cx).state;
                state.diff_is_current(&based_on.index)
            })
    }

    /// Whether a part can be staged or unstaged from the diff on screen.
    fn patch_basis(&self, cx: &Context<Self>) -> PatchBasis {
        if self.files_waiting() {
            return PatchBasis::Busy;
        }
        let based_on = self.diff_expects(cx);
        self.session.read(cx).state.patch_basis(based_on.as_ref())
    }

    /// The session moved. Only a new read can change the list or the diff.
    fn session_changed(&mut self, cx: &mut Context<Self>) {
        let (paused, rebase_edit, rebase_done, finished) = {
            let state = &self.session.read(cx).state;
            if let Some(op) = &state.ops.running
                && self.named_op.as_ref().is_none_or(|(id, _)| *id != op.id)
            {
                self.finishing_op = sync::done(&op.request).map(|text| (op.id, text));
                self.named_op = sync::what(&op.request)
                    .or_else(|| match &op.request {
                        invoke_core::WriteRequest::Commit { amend: true, .. } => {
                            Some("Amending commit".into())
                        }
                        invoke_core::WriteRequest::Commit { .. } => Some("Creating commit".into()),
                        _ => None,
                    })
                    .map(|label| (op.id, label));
            }
            let paused = matches!(
                &state.snapshot,
                Snapshot::Read { disk, .. } if disk.phase.operation().is_some()
            );
            let rebase_edit = matches!(
                &state.snapshot,
                Snapshot::Read { disk, .. }
                    if matches!(
                        &disk.phase,
                        Phase::Rebasing {
                            pause: RebasePause::Edit,
                            conflicts,
                            ..
                        } if conflicts.unresolved_count() == 0
                    )
            );
            // A new error or refusal replaces the one on screen; a later
            // success does not take it away (it stays until dismissed).
            if state.notice != self.seen_notice {
                self.seen_notice = state.notice.clone();
                if let Some(new) = state
                    .notice
                    .as_ref()
                    .filter(|new| stays_until_dismissed(new))
                {
                    let label = match (new, &self.named_op) {
                        (Notice::OpEnded { op, .. }, Some((id, label))) if op == id => {
                            Some(label.clone())
                        }
                        _ => None,
                    };
                    self.stuck = Some((new.clone(), label));
                    self.notice_details = false;
                }
            }
            // The network operation ended: say so if it succeeded. Failures
            // and cancels come through the notice like any other.
            let ended = match &state.notice {
                Some(Notice::OpEnded { op, outcome }) => {
                    Some((*op, matches!(outcome, invoke_core::OpOutcome::Succeeded)))
                }
                _ => None,
            };
            let finished = match ended {
                Some((op, succeeded))
                    if self.finishing_op.as_ref().is_some_and(|(id, _)| *id == op) =>
                {
                    self.finishing_op
                        .take()
                        .filter(|_| succeeded)
                        .map(|(_, text)| text)
                }
                _ => None,
            };
            (
                paused,
                rebase_edit,
                state.rebase == RebaseState::Done,
                finished,
            )
        };
        let (is_fresh, new_read_failed, failing) = {
            let state = &self.session.read(cx).state;
            let is_fresh = matches!(state.reads.freshness, invoke_core::Freshness::Fresh);
            let new_read_failed = match &state.notice {
                Some(notice @ Notice::ReadFailed { .. }) => Some(notice.clone()),
                _ => None,
            };
            let failing = !is_fresh
                && (matches!(state.reads.freshness, invoke_core::Freshness::Failed { .. })
                    || new_read_failed.is_some());
            (is_fresh, new_read_failed, failing)
        };
        if is_fresh {
            self.read_failed_notice = None;
            self.read_failed_details = false;
        } else if let Some(notice) = new_read_failed {
            self.read_failed_notice = Some(notice);
        }
        let mut read_failed = std::mem::take(&mut self.read_failed);
        read_failed.set(failing, |view: &mut Self| &mut view.read_failed, cx);
        self.read_failed = read_failed;
        // The review says "Pushed to …" itself.
        if let Some(text) = finished
            && self.page != Page::Review
        {
            self.show_success(Success::Finished(text), cx);
        }
        if paused && !self.was_paused {
            self.was_paused = true;
            self.was_rebase_edit = rebase_edit;
            self.show(
                if rebase_edit {
                    Page::Rebase
                } else {
                    Page::Conflicts
                },
                cx,
            );
        } else if paused && self.was_paused {
            if self.was_rebase_edit != rebase_edit {
                self.was_rebase_edit = rebase_edit;
                self.show(
                    if rebase_edit {
                        Page::Rebase
                    } else {
                        Page::Conflicts
                    },
                    cx,
                );
            }
        } else if !paused && self.was_paused {
            self.was_paused = false;
            self.was_rebase_edit = false;
            if matches!(self.page, Page::Conflicts | Page::Rebase) {
                self.show(Page::History, cx);
            }
        } else if !paused && self.page == Page::Rebase && rebase_done {
            self.show(Page::History, cx);
        }
        if matches!(self.bulk, Bulk::Running) && self.settled(cx) {
            self.bulk = Bulk::Idle;
        }
        self.next_in_queue(cx);
        let Snapshot::Read { read, disk } = &self.session.read(cx).state.snapshot else {
            cx.notify();
            return;
        };
        let (read, status) = (*read, disk.status.clone());
        if self.last_read == Some(read) {
            cx.notify();
            return;
        }
        self.last_read = Some(read);
        match self.selected.clone() {
            // Still changed where it was: show the new content, keep the place.
            Some((section, path)) if has(&status, section, &path) => {
                self.load(section, path, Load::Refresh, cx)
            }
            // Moved to the other half (staged or unstaged away).
            Some((section, path)) => {
                let other = match section {
                    Section::Staged => Section::Unstaged,
                    Section::Unstaged => Section::Staged,
                };
                if has(&status, other, &path) {
                    // Same file, other half: no "Reading the diff…" in
                    // between, the old diff stays until the new one is ready.
                    self.confirm.clear();
                    self.selected = Some((other, path.clone()));
                    self.load(other, path, Load::Moved, cx);
                } else {
                    self.clear(cx);
                }
            }
            // Nothing chosen yet: open the first file.
            None => {
                let first = [Section::Unstaged, Section::Staged]
                    .into_iter()
                    .find_map(|section| {
                        files_of(&status, section, None)
                            .into_iter()
                            .next()
                            .map(|path| (section, path))
                    });
                if let Some((section, path)) = first {
                    self.select(section, path, cx);
                }
            }
        }
        cx.notify();
    }

    fn clear(&mut self, cx: &mut Context<Self>) {
        self.confirm.clear();
        self.selected = None;
        self.request += 1;
        self.diff.update(cx, |diff, cx| {
            diff.set_content(DiffContent::Message("No file selected".into()), cx)
        });
    }

    fn select(&mut self, section: Section, path: RepoPath, cx: &mut Context<Self>) {
        self.confirm.clear();
        self.selected = Some((section, path.clone()));
        self.diff
            .update(cx, |diff, cx| diff.set_content(DiffContent::Loading, cx));
        self.load(section, path, Load::Chosen, cx);
        cx.notify();
    }

    /// Reads and diffs the file on a background thread, then shows it as
    /// `how` says.
    fn load(&mut self, section: Section, path: RepoPath, how: Load, cx: &mut Context<Self>) {
        self.request += 1;
        let request = self.request;
        let paths = self.session.read(cx).discovered.paths.clone();
        let keep_place = how == Load::Refresh;
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move {
                        let mut loaded = diff_load::load(&paths, &path, section);
                        // A diff replacing one on screen comes with its
                        // colours, so the text never shows plain in between.
                        if how != Load::Chosen
                            && let Loaded::Diff(data) = &mut loaded
                        {
                            let (old, new) =
                                diff_view::highlight_sides(&path.0, &data.diff.old, &data.diff.new);
                            data.old_spans = old;
                            data.new_spans = new;
                        }
                        loaded
                    }
                })
                .await;
            let coloured = how != Load::Chosen;
            let name = path.0.clone();
            let texts = this
                .update(cx, |this, cx| {
                    if this.request != request {
                        return None;
                    }
                    match loaded {
                        Loaded::Message(text) => {
                            this.diff.update(cx, |diff, cx| {
                                diff.set_content(DiffContent::Message(text.into()), cx)
                            });
                            None
                        }
                        Loaded::FileMessage { path, text, mode } => {
                            this.diff.update(cx, |diff, cx| {
                                diff.set_content(
                                    DiffContent::FileMessage {
                                        path: path.into(),
                                        text: text.into(),
                                        mode,
                                    },
                                    cx,
                                )
                            });
                            None
                        }
                        Loaded::Diff(data) => {
                            // Already coloured: nothing to add after.
                            let texts =
                                (!coloured).then(|| (data.diff.old.clone(), data.diff.new.clone()));
                            this.diff.update(cx, |diff, cx| {
                                let content = DiffContent::Text(data);
                                if keep_place {
                                    diff.replace_content(content, cx)
                                } else {
                                    diff.set_content(content, cx)
                                }
                            });
                            texts
                        }
                    }
                })
                .ok()
                .flatten();
            let Some((old, new)) = texts else { return };
            let spans = cx
                .background_executor()
                .spawn({
                    let name = name.clone();
                    async move { diff_view::highlight_sides(&name, &old, &new) }
                })
                .await;
            this.update(cx, |this, cx| {
                if this.request == request {
                    this.diff
                        .update(cx, |diff, cx| diff.set_spans(spans.0, spans.1, cx));
                }
            })
            .ok();
        })
        .detach();
    }

    /// A hunk or a set of lines was chosen in the diff.
    fn diff_event(&mut self, event: &DiffEvent, cx: &mut Context<Self>) {
        let Some((section, path)) = self.selected.clone() else {
            return;
        };
        let (part, discard) = match event {
            DiffEvent::ToggleFile => {
                self.enqueue(vec![(section, path)], cx);
                return;
            }
            DiffEvent::Hunk { hunk } => (Part::Hunk(*hunk), false),
            DiffEvent::Lines { hunk, lines } => (
                Part::Lines {
                    hunk: *hunk,
                    lines: lines.clone(),
                },
                false,
            ),
            DiffEvent::DiscardFile => (Part::File, true),
            DiffEvent::DiscardHunk { hunk } => (Part::Hunk(*hunk), true),
            DiffEvent::DiscardLines { hunk, lines } => (
                Part::Lines {
                    hunk: *hunk,
                    lines: lines.clone(),
                },
                true,
            ),
            DiffEvent::PullLfs => {
                self.deliver(Event::LfsPullRequested { path: Some(path) }, cx);
                return;
            }
            DiffEvent::Blame => {
                self.inspect_change(FileMode::Blame, cx);
                return;
            }
            DiffEvent::FileHistory => {
                self.inspect_change(FileMode::History, cx);
                return;
            }
        };
        if discard && part == Part::File {
            self.prepare_discard(vec![path], cx);
            return;
        }
        // F1 `A4`: a hunk or line acts on the diff on screen. While one of
        // our writes runs or waits, the click waits too. Once `HEAD` or the
        // index moved, or a read is still to land, the core would refuse the
        // request as stale.
        if discard {
            if self.diff_is_current(cx) {
                self.ask_to_discard(&path, &part, cx);
            } else {
                cx.notify();
            }
            return;
        }
        match self.patch_basis(cx) {
            PatchBasis::Current => {}
            PatchBasis::Busy => {
                cx.notify();
                return;
            }
            PatchBasis::Older => {
                // Say so, and read again: every new read loads the diff
                // again (`session_changed`), so the next click can succeed.
                self.deliver(Event::RefreshRequested, cx);
                self.local_notice = notice::message(&Notice::Refused {
                    action: match section {
                        Section::Unstaged => Action::Stage,
                        Section::Staged => Action::Unstage,
                    },
                    reason: Refusal::StaleDiff,
                })
                .map(|message| message.text);
                cx.notify();
                return;
            }
        }
        let request = {
            let view = self.diff.read(cx);
            let Some(data) = view.data() else { return };
            let Some(inputs) = &data.inputs else { return };
            staging::request(section, &path, &data.diff, inputs, &part)
        };
        if let Some(request) = request {
            self.deliver(request, cx);
        }
    }

    /// Builds the discard of `part` of the file on show from the diff as it
    /// is shown, and asks before sending it.
    fn ask_to_discard(&mut self, path: &RepoPath, part: &Part, cx: &mut Context<Self>) {
        let confirm = {
            let view = self.diff.read(cx);
            let Some(data) = view.data() else { return };
            let Some(inputs) = &data.inputs else { return };
            let Some(event) = staging::discard_request(path, &data.diff, inputs, part) else {
                return;
            };
            let (text, button) = discard::describe(path, &data.diff, inputs, part);
            Confirm {
                text,
                button,
                what: What::Request(Box::new(event)),
            }
        };
        // This confirmation is the newest; a file list still being prepared
        // must not replace it.
        self.local_notice = None;
        self.confirm.show(confirm);
        cx.notify();
    }

    fn prepare_discard(&mut self, files: Vec<RepoPath>, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        let paths = self.session.read(cx).discovered.paths.clone();
        let ticket = self.confirm.start();
        cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { discard::prepare(&paths, files) })
                .await;
            this.update(cx, |this, cx| {
                match this.confirm.finish(ticket, result) {
                    None => return,
                    Some(Ok(())) => this.local_notice = None,
                    Some(Err(error)) => this.local_notice = Some(error),
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The user said yes.
    fn confirm_discard(&mut self, cx: &mut Context<Self>) {
        let Some(confirm) = self.confirm.take() else {
            return;
        };
        match confirm.what {
            What::Request(event) => self.deliver(*event, cx),
            What::Files(files) => {
                self.queue.extend(
                    files
                        .into_iter()
                        .map(|event| QueuedFile::Discard(Box::new(event))),
                );
                self.next_in_queue(cx);
            }
        }
        cx.notify();
    }

    fn cancel_discard(&mut self, cx: &mut Context<Self>) {
        self.confirm.clear();
        cx.notify();
    }

    fn deliver(&mut self, event: Event, cx: &mut Context<Self>) {
        self.local_notice = None;
        self.session
            .update(cx, |session, cx| session.deliver(event, cx));
    }

    /// Something in the tree was clicked.
    fn tree_action(&mut self, action: TreeAction, cx: &mut Context<Self>) {
        let Some(status) = self.status(cx) else {
            return;
        };
        let status = self.filtered_status(status, cx);
        match action {
            TreeAction::Select { section, path } => self.select(section, RepoPath(path), cx),
            TreeAction::Collapse { section, dir } => {
                if !self.collapsed.remove(&(section, dir.clone())) {
                    self.collapsed.insert((section, dir));
                }
                cx.notify();
            }
            TreeAction::ToggleFile { section, path } => self.enqueue(
                files_of(&status, section, None)
                    .into_iter()
                    .filter(|p| p.0 == path)
                    .map(|p| (section, p))
                    .collect(),
                cx,
            ),
            TreeAction::ToggleDir { section, dir } => self.enqueue(
                files_of(&status, section, Some(&dir))
                    .into_iter()
                    .map(|p| (section, p))
                    .collect(),
                cx,
            ),
            TreeAction::FileMenu {
                section,
                path,
                position,
            } => {
                self.file_menu = Some((section, path, position));
                cx.notify();
            }
            TreeAction::DiscardAll => {
                self.prepare_discard(files_of(&status, Section::Unstaged, None), cx);
            }
            TreeAction::All { section } => self.enqueue(
                files_of(&status, section, None)
                    .into_iter()
                    .map(|p| (section, p))
                    .collect(),
                cx,
            ),
        }
    }

    /// "Apply .patch…": asks for a patch file, then applies it to the working
    /// tree through the guarded `shell::quick` write. Refused when the index
    /// moved since this view's last read.
    fn apply_patch_file(&mut self, cx: &mut Context<Self>) {
        let session = self.session.read(cx);
        let Some(disk) = session.state.snapshot.disk() else {
            return;
        };
        let (ops, index) = (session.quick.clone(), disk.index.clone());
        let chosen = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Apply patch".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = chosen.await else {
                return;
            };
            let Some(patch) = paths.into_iter().next() else {
                return;
            };
            let result = cx
                .background_executor()
                .spawn(async move { ops.apply_patch(&index, &patch) })
                .await;
            this.update(cx, |view, cx| {
                view.local_notice = Some(match result {
                    Ok(()) => "Patch applied to the working tree.".to_owned(),
                    Err(error) => error,
                });
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    /// The right-click menu of a file in the Changes list.
    fn render_file_menu(&mut self, cx: &mut Context<Self>) -> Option<gpui::AnyElement> {
        let (section, path, position) = self.file_menu.clone()?;
        let status = self.status(cx)?;
        let untracked = section == Section::Unstaged
            && status
                .entries
                .iter()
                .any(|e| e.path.0 == path && e.unstaged == Some(FileChange::Untracked));
        let source = match (untracked, section) {
            (true, _) => PatchSource::Untracked,
            (false, Section::Staged) => PatchSource::Staged,
            (false, Section::Unstaged) => PatchSource::Unstaged,
        };
        let session = self.session.read(cx);
        let (paths, git) = (session.discovered.paths.clone(), session.git.clone());
        let editor = crate::settings::load().external_editor;
        let target = FileTarget {
            path: path.clone(),
            untracked,
            source,
        };
        let (reporter, closer, outside) = (cx.entity(), cx.entity(), cx.entity());
        let report: Report = Rc::new(move |error, cx| {
            reporter.update(cx, |view, cx| {
                view.local_notice = Some(error);
                cx.notify();
            })
        });
        let close: Close = Rc::new(move |cx| {
            closer.update(cx, |view, cx| {
                view.file_menu = None;
                cx.notify();
            })
        });
        let mut items = file_menu_items(&target, &paths, &git, &editor, report, close);
        let (apply, apply_close) = (cx.entity(), cx.entity());
        items.push(
            ui::MenuItem::new("file-menu-apply-patch", IconName::FileText, "Apply .patch…")
                .description("Apply a patch file to the working tree")
                .on_click(move |_, _, cx| {
                    apply_close.update(cx, |view, cx| {
                        view.file_menu = None;
                        cx.notify();
                    });
                    apply.update(cx, |view, cx| view.apply_patch_file(cx));
                }),
        );
        let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
        Some(
            deferred(
                anchored()
                    .position(position)
                    .snap_to_window_with_margin(ui::menu_window_margin())
                    .child(
                        menu_surface("file-context-menu", SIDEBAR, cx)
                            .on_mouse_down_out(move |_, _, cx| {
                                outside.update(cx, |view, cx| {
                                    view.file_menu = None;
                                    cx.notify();
                                })
                            })
                            .child(menu_label(name, cx))
                            .children(items),
                    ),
            )
            .into_any_element(),
        )
    }

    fn enqueue(&mut self, files: Vec<(Section, RepoPath)>, cx: &mut Context<Self>) {
        self.local_notice = None;
        self.queue.extend(
            files
                .into_iter()
                .map(|(section, path)| QueuedFile::Toggle(section, path)),
        );
        self.next_in_queue(cx);
    }

    /// Starts the next queued file if nothing else is in progress.
    fn next_in_queue(&mut self, cx: &mut Context<Self>) {
        if !matches!(self.bulk, Bulk::Idle) || !self.settled(cx) {
            return;
        }
        let Some(disk) = self.session.read(cx).state.fresh_disk() else {
            return;
        };
        while let Some(file) = self.queue.pop_front() {
            let event = match file {
                QueuedFile::Toggle(section, path) => {
                    // The toggles of one section that follow go with it, as
                    // one write: a folder or "Stage all" is one git run.
                    let mut paths = Vec::new();
                    if has(&disk.status, section, &path) {
                        paths.push(path);
                    }
                    while let Some(QueuedFile::Toggle(next, _)) = self.queue.front()
                        && *next == section
                    {
                        if let Some(QueuedFile::Toggle(_, path)) = self.queue.pop_front()
                            && has(&disk.status, section, &path)
                        {
                            paths.push(path);
                        }
                    }
                    if paths.is_empty() {
                        continue;
                    }
                    staging::files_request(section, paths, disk.index.clone())
                }
                QueuedFile::Discard(event) => *event,
            };
            self.bulk = Bulk::Running;
            self.deliver(event, cx);
            break;
        }
    }

    fn undo(&mut self, cx: &mut Context<Self>) {
        self.clear_success();
        self.deliver(Event::UndoRequested, cx);
    }

    /// Puts up the success banner and starts its clock. Replacing a banner
    /// that is already under the pointer keeps it hovered until the pointer
    /// leaves (P20 C4).
    fn show_success(&mut self, success: Success, cx: &mut Context<Self>) {
        let keep_hover = self.success.is_some() && self.success_hovered;
        self.success = Some(success);
        self.success_hovered = keep_hover;
        if keep_hover {
            self.success_timer = None;
        } else {
            self.arm_success_timer(cx);
        }
        cx.notify();
    }

    fn arm_success_timer(&mut self, cx: &mut Context<Self>) {
        self.success_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SUCCESS_TTL).await;
            this.update(cx, |view, cx| {
                view.clear_success();
                cx.notify();
            })
            .ok();
        }));
    }

    fn clear_success(&mut self) {
        self.success = None;
        self.success_hovered = false;
        self.success_timer = None;
    }

    /// The clock stops while the pointer is on the banner, and starts over
    /// when it leaves, so a banner being read does not vanish.
    fn hover_success(&mut self, hovered: bool, cx: &mut Context<Self>) {
        if self.success.is_none() || hovered == self.success_hovered {
            return;
        }
        self.success_hovered = hovered;
        if hovered {
            self.success_timer = None;
        } else {
            self.arm_success_timer(cx);
        }
    }

    /// Dismisses the stuck error/refusal banner only; never touches the
    /// success banner or an active lasting read failure (P20 C2, C3).
    fn dismiss_stuck(&mut self, cx: &mut Context<Self>) {
        self.local_notice = None;
        self.stuck = None;
        self.notice_details = false;
        self.session.update(cx, |session, cx| {
            if !matches!(session.state.notice, Some(Notice::ReadFailed { .. })) {
                session.deliver(Event::NoticeDismissed, cx);
            }
        });
        cx.notify();
    }

    /// Dismisses the lasting read-failure banner only (P20 C2, C3).
    fn dismiss_read_failed(&mut self, cx: &mut Context<Self>) {
        self.read_failed_notice = None;
        self.read_failed_details = false;
        self.session.update(cx, |session, cx| {
            if matches!(session.state.notice, Some(Notice::ReadFailed { .. })) {
                session.deliver(Event::NoticeDismissed, cx);
            }
        });
        cx.notify();
    }

    /// Dismisses the success banner only; never clears an unread error or
    /// read failure (P20 C2).
    fn dismiss_success(&mut self, cx: &mut Context<Self>) {
        self.clear_success();
        cx.notify();
    }
}

impl Render for RepoView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let file_menu = if self.page == Page::Changes {
            self.render_file_menu(cx)
        } else {
            None
        };
        let p = cx.palette();
        let ring = focus::ring_color(cx);
        let commit_ready = self.page == Page::Changes && self.commit.read(cx).is_ready(cx);
        self.sync_buttons
            .update(cx, |sync, _| sync.set_suppress_primary(commit_ready));

        let session = self.session.read(cx);
        let summary_state = Summary::of(&session.state);
        let changes_badge = summary_state.badge();
        let summary_reading = summary_state.reading;
        let head_label = summary_state.head.clone();
        let compact_tracking = summary_state.compact_tracking();
        let phase_text = summary_state.phase;
        let summary_stale = summary_state.stale;
        let watch_error = session.watch_error.clone();
        let disk_phase = session.state.snapshot.disk().map(|disk| &disk.phase);
        let filtering = !self.changes_filter.read(cx).text().trim().is_empty();
        let status_mode = self.status_mode;
        let rows: Vec<TreeRow> = match &session.state.snapshot {
            Snapshot::Read { disk, .. } => {
                let filtered = self.filtered_status(disk.status.clone(), cx);
                match status_mode {
                    StatusViewMode::File => file_rows(&filtered),
                    StatusViewMode::Tree => compact_tree_rows(&filtered, &self.collapsed),
                }
            }
            Snapshot::NotRead => Vec::new(),
        };
        let total_changes = match &session.state.snapshot {
            Snapshot::Read { disk, .. } => disk.status.entries.len(),
            Snapshot::NotRead => 0,
        };
        let has_unstaged = rows.iter().any(|row| {
            matches!(
                row,
                TreeRow::Header {
                    section: Section::Unstaged,
                    ..
                }
            )
        });
        let changes_branch = head_label.clone();
        let discard_all = cx.entity();
        let undo_label = session
            .state
            .undo
            .top()
            .ok()
            .map(|entry| entry.point.label.clone());
        // A lasting read failure gets its own banner above any stuck error or
        // refusal so neither hides the other (P20 C3). A rejected push is the
        // sync strip's.
        let read_failed_message = self
            .read_failed
            .shown()
            .then(|| self.read_failed_notice.as_ref().and_then(notice::message))
            .flatten();
        let notice = self.stuck.as_ref().and_then(|(stuck, label)| {
            notice::message(stuck).map(|mut message| {
                if let Some(label) = label {
                    message.text = format!("{label} · {}", message.text);
                }
                message
            })
        });
        let selected: Option<(Section, SharedString)> = self
            .selected
            .as_ref()
            .map(|(section, path)| (*section, path.0.clone().into()));
        let this = cx.entity();
        let undo = cx.entity();
        let show_rebase_tab = self.page == Page::Rebase
            || self.was_rebase_edit
            || matches!(
                session.state.rebase,
                RebaseState::Editing { .. }
                    | RebaseState::Queued(_)
                    | RebaseState::Running { .. }
                    | RebaseState::Reading { .. }
            );
        let page_title = match self.page {
            Page::Changes => "Changes",
            Page::History => "History",
            Page::Reflog => "Reflog",
            Page::PullRequests => "Pull requests",
            Page::Review => "Review & push",
            Page::Conflicts => "Conflicts",
            Page::Rebase => "Rebase",
            Page::FileInsights => "File insights",
        };
        let can_show_sidebar = !matches!(self.page, Page::Review | Page::Conflicts | Page::Rebase);
        let sidebar_visible = can_show_sidebar && !self.sidebar_collapsed;

        // Single unified contextual header inside the elevated workspace sheet.
        let toggle_sidebar = cx.entity();
        let open_conflicts = cx.entity();
        let open_rebase = cx.entity();
        let (nav_back, nav_forward) = (cx.entity(), cx.entity());
        let (can_back, can_forward) = (self.can_nav_back(), self.can_nav_forward());
        let jump_head = cx.entity();
        let view_header = div()
            .flex()
            .flex_wrap()
            .flex_none()
            .items_center()
            .gap(px(SPACE_2))
            .min_h(px(TOOLBAR))
            .w_full()
            .px(px(SPACE_3))
            .py(px(SPACE_1))
            .bg(hsla(p.bg_panel))
            .border_b_1()
            .border_color(hsla(p.line))
            .child(
                Button::new("nav-back", "")
                    .tooltip("Back (Alt+Left)")
                    .icon(IconName::ArrowLeft)
                    .ghost()
                    .compact()
                    .disabled(!can_back)
                    .on_click(move |_, _, cx| nav_back.update(cx, |view, cx| view.nav_back(cx))),
            )
            .child(
                Button::new("nav-forward", "")
                    .tooltip("Forward (Alt+Right)")
                    .icon(IconName::ArrowRight)
                    .ghost()
                    .compact()
                    .disabled(!can_forward)
                    .on_click(move |_, _, cx| {
                        nav_forward.update(cx, |view, cx| view.nav_forward(cx))
                    }),
            )
            .children(can_show_sidebar.then(|| {
                Button::new("toggle-sidebar", "")
                    .tooltip("Toggle sidebar (Ctrl+B)")
                    .icon(IconName::PanelLeft)
                    .ghost()
                    .compact()
                    .on_click(move |_, _, cx| {
                        toggle_sidebar.update(cx, |view, cx| view.toggle_sidebar(cx));
                    })
            }))
            .child(
                div()
                    .flex_none()
                    .text_style(&TEXT_BODY_MEDIUM, cx)
                    .font_weight(FontWeight(600.0))
                    .text_color(hsla(p.ink))
                    .child(page_title),
            )
            .child(
                div()
                    .flex_none()
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(p.ink_faint))
                    .child("/"),
            )
            .child(if summary_reading {
                div()
                    .flex_none()
                    .text_style(&TEXT_SMALL, cx)
                    .text_color(hsla(p.ink_muted))
                    .child("Reading repository…")
            } else {
                div()
                    .flex()
                    .min_w(px(0.))
                    .items_center()
                    .gap(px(SPACE_2))
                    .overflow_hidden()
                    .child(Icon::new(IconName::Branch).small().color(p.accent))
                    // The branch is where HEAD is: clicking it goes there.
                    .child(
                        div()
                            .id("header-jump-to-head")
                            .role(gpui::Role::Button)
                            .aria_label("Jump to HEAD")
                            .rounded(px(RADIUS_SM))
                            .cursor_pointer()
                            .hover(|style| style.opacity(0.85))
                            .tooltip(|_, cx| {
                                ui::components::text_tooltip("Jump to HEAD (Ctrl+H)".into(), cx)
                            })
                            .on_click(move |_, _, cx| {
                                jump_head.update(cx, |view, cx| view.jump_to_head(cx));
                            })
                            .child(Pill::new(head_label).compact().max_w(SIDEBAR)),
                    )
                    .children(compact_tracking.map(|tracking| {
                        div()
                            .min_w(px(0.))
                            .truncate()
                            .text_style(&TEXT_CODE_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(tracking)
                    }))
            })
            .children(
                (self.was_paused && !self.was_rebase_edit && self.page != Page::Conflicts).then(
                    || {
                        Button::new("open-active-conflicts", "Conflicts")
                            .danger()
                            .compact()
                            .on_click(move |_, _, cx| {
                                open_conflicts
                                    .update(cx, |view, cx| view.show(Page::Conflicts, cx));
                            })
                    },
                ),
            )
            .children((show_rebase_tab && self.page != Page::Rebase).then(|| {
                Button::new("open-active-rebase", "Rebase")
                    .compact()
                    .on_click(move |_, _, cx| {
                        open_rebase.update(cx, |view, cx| view.show(Page::Rebase, cx));
                    })
            }))
            .child(div().flex_1().min_w(px(SPACE_2)))
            .child(self.repo_menu.clone())
            .children((self.page != Page::Review).then(|| self.sync_buttons.clone()));

        let mut banners = div().flex().flex_col().flex_none().gap(px(SPACE_2));
        let mut any = false;
        if let (Some(phase), Some(text)) = (disk_phase, phase_text) {
            if *phase == Phase::Bisecting {
                banners = banners.child(Banner::new(BannerKind::Info, text));
                any = true;
            } else if phase.operation().is_some()
                && !matches!(phase, Phase::Rebasing { .. })
                && !matches!(self.page, Page::Conflicts | Page::Rebase)
            {
                banners = banners.child(Banner::new(BannerKind::Warning, text));
                any = true;
            }
        }
        if let Some(error) = watch_error {
            banners = banners.child(Banner::new(
                BannerKind::Warning,
                format!(
                    "Changes made outside Invoke Git will not show up on their own ({error}). Press F5 to refresh."
                ),
            ));
            any = true;
        }
        if summary_stale && self.read_failed.shown() {
            banners = banners.child(Banner::new(
                BannerKind::Error,
                "The last read failed. What you see may be out of date.",
            ));
            any = true;
        }
        if !matches!(self.page, Page::Conflicts | Page::Rebase)
            && let Some(disk) = session.state.snapshot.disk()
            && let Phase::Rebasing {
                step,
                total,
                conflicts,
                pause,
                ..
            } = &disk.phase
        {
            let branch = origin_label(disk);
            let heading = paused_heading(*step, *total, *pause, &branch);
            let busy = session.state.ops.running.is_some();
            let ready = matches!(
                invoke_core::continue_gate(disk),
                invoke_core::ContinueGate::Ready
            );
            let (cont, skip, open) = (cx.entity(), cx.entity(), cx.entity());
            let mut banner = Banner::new(BannerKind::Warning, heading);
            if conflicts.unresolved_count() > 0 {
                banner = banner.action(
                    Button::new("banner-open-conflicts", "Open Conflicts")
                        .primary()
                        .on_click(move |_, _, cx| {
                            open.update(cx, |view, cx| view.show(Page::Conflicts, cx))
                        }),
                );
            } else {
                banner = banner
                    .action(
                        Button::new("banner-rebase-continue", "Continue rebase")
                            .primary()
                            .disabled(!ready || busy)
                            .on_click(move |_, _, cx| {
                                cont.update(cx, |view, cx| {
                                    view.deliver(Event::ContinueRequested, cx)
                                })
                            }),
                    )
                    .action(
                        Button::new("banner-rebase-skip", "Skip")
                            .disabled(busy)
                            .on_click(move |_, _, cx| {
                                skip.update(cx, |view, cx| view.deliver(Event::SkipRequested, cx))
                            }),
                    )
                    .action(
                        Button::new("banner-open-rebase", "Rebase")
                            .ghost()
                            .on_click(move |_, _, cx| {
                                open.update(cx, |view, cx| view.show(Page::Rebase, cx))
                            }),
                    );
            }
            banners = banners.child(banner);
            any = true;
        }
        if let Some(confirm) = self.confirm.shown() {
            let (yes, no) = (cx.entity(), cx.entity());
            banners = banners.child(
                Banner::new(BannerKind::Warning, confirm.text.clone())
                    .action(
                        Button::new("confirm-discard", confirm.button.clone())
                            .danger()
                            .on_click(move |_, _, cx| {
                                yes.update(cx, |view, cx| view.confirm_discard(cx))
                            }),
                    )
                    .action(Button::new("cancel-discard", "Cancel").ghost().on_click(
                        move |_, _, cx| no.update(cx, |view, cx| view.cancel_discard(cx)),
                    )),
            );
            any = true;
        }
        if let Some(text) = &self.local_notice {
            banners = banners.child(
                Banner::new(BannerKind::Warning, text.clone()).action(
                    Button::new("dismiss-local-notice", "Dismiss")
                        .ghost()
                        .on_click(cx.listener(|view, _, _, cx| {
                            view.local_notice = None;
                            cx.notify();
                        })),
                ),
            );
            any = true;
        }
        if let Some(message) = read_failed_message {
            let kind = match message.tone {
                Tone::Warning => BannerKind::Warning,
                Tone::Error => BannerKind::Error,
            };
            let mut banner = Banner::new(kind, message.text).action(
                Button::new("dismiss-read-failed", "Dismiss")
                    .ghost()
                    .on_click(cx.listener(|view, _, _, cx| view.dismiss_read_failed(cx))),
            );
            if message.details.is_some() {
                banner = banner.action(
                    Button::new(
                        "toggle-read-failed-output",
                        if self.read_failed_details {
                            "Hide Git output"
                        } else {
                            "Git output"
                        },
                    )
                    .ghost()
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.read_failed_details = !view.read_failed_details;
                        cx.notify();
                    })),
                );
            }
            banners = banners.child(banner);
            if self.read_failed_details
                && let Some(details) = message.details
            {
                banners = banners.child(
                    div()
                        .id("read-failed-git-output")
                        .overflow_y_scroll()
                        .max_h(px(SIDEBAR_MIN))
                        .min_w(px(0.))
                        .px(px(SPACE_3))
                        .py(px(SPACE_2))
                        .text_style(&TEXT_CODE_SMALL, cx)
                        .child(details),
                );
            }
            any = true;
        }
        if let Some(message) = notice {
            let kind = match message.tone {
                Tone::Warning => BannerKind::Warning,
                Tone::Error => BannerKind::Error,
            };
            let mut banner = Banner::new(kind, message.text).action(
                Button::new("dismiss-notice", "Dismiss")
                    .ghost()
                    .on_click(cx.listener(|view, _, _, cx| view.dismiss_stuck(cx))),
            );
            if message.details.is_some() {
                banner = banner.action(
                    Button::new(
                        "toggle-git-output",
                        if self.notice_details {
                            "Hide Git output"
                        } else {
                            "Git output"
                        },
                    )
                    .ghost()
                    .on_click(cx.listener(|view, _, _, cx| {
                        view.notice_details = !view.notice_details;
                        cx.notify();
                    })),
                );
            }
            banners = banners.child(banner);
            if self.notice_details
                && let Some(details) = message.details
            {
                banners = banners.child(
                    div()
                        .id("git-output")
                        .overflow_y_scroll()
                        .max_h(px(SIDEBAR_MIN))
                        .min_w(px(0.))
                        .px(px(SPACE_3))
                        .py(px(SPACE_2))
                        .text_style(&TEXT_CODE_SMALL, cx)
                        .child(details),
                );
            }
            any = true;
        }
        if let Some(success) = &self.success {
            let review_offered = *success == Success::Committed
                && session.state.fresh_disk().is_some()
                && sync::plan(&session.state)
                    .is_some_and(|plan| plan.can_push() && (plan.ahead() > 0 || plan.publishes()));
            let banner = match success {
                Success::Committed => review_offered.then(|| {
                    Banner::new(BannerKind::Success, "Commit created").action(
                        Button::new("commit-created-review", "Review & push")
                            .on_click(cx.listener(|view, _, _, cx| view.open_review(cx))),
                    )
                }),
                Success::Finished(text) => Some(Banner::new(BannerKind::Success, text.clone())),
            };
            if let Some(banner) = banner {
                // Hovering keeps it; see `hover_success`.
                banners =
                    banners.child(
                        div()
                            .id("success-banner")
                            .on_hover(cx.listener(|view, hovered: &bool, _, cx| {
                                view.hover_success(*hovered, cx)
                            }))
                            .child(banner.action(
                                Button::new("success-dismiss", "Dismiss").ghost().on_click(
                                    cx.listener(|view, _, _, cx| view.dismiss_success(cx)),
                                ),
                            )),
                    );
                any = true;
            }
        }
        let banners = any.then(|| {
            banners
                .p(px(SPACE_2))
                .border_b_1()
                .border_color(hsla(p.line))
        });

        let body = match self.page {
            Page::Reflog => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.reflog.clone()),
            Page::PullRequests => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.pull_requests.clone()),
            Page::FileInsights => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.file_insights.clone()),
            Page::Conflicts => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.conflicts.clone()),
            Page::Rebase => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.rebase.clone()),
            Page::Review => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.review.clone()),
            Page::History => div()
                .flex()
                .flex_1()
                .min_h(px(0.))
                .child(self.history.clone()),
            Page::Changes => {
                let resize_changes = cx.entity();
                let clear_filter = cx.entity();
                let switch_mode = cx.entity();
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .min_w(px(0.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_none()
                            .w(px(self.changes_w))
                            .max_w(gpui::relative(0.46))
                            .bg(hsla(p.bg_panel))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_2))
                                    .h(px(TOOLBAR))
                                    .px(px(ui::scrollbar::WIDTH))
                                    .border_b_1()
                                    .border_color(hsla(p.line))
                                    .children(has_unstaged.then(|| {
                                        div().flex_none().child(
                                            Button::new("discard-all-unstaged", "")
                                                .tooltip("Discard all unstaged changes")
                                                .icon(IconName::Trash)
                                                .danger_ghost()
                                                .compact()
                                                .on_click(move |_, _, cx| {
                                                    discard_all.update(cx, |view, cx| {
                                                        view.tree_action(TreeAction::DiscardAll, cx)
                                                    })
                                                }),
                                        )
                                    }))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .items_center()
                                            .gap(px(SPACE_2))
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_style(&TEXT_BODY, cx)
                                                    .text_color(hsla(p.ink))
                                                    .child(format!(
                                                        "{total_changes} file change{} on",
                                                        if total_changes == 1 { "" } else { "s" }
                                                    )),
                                            )
                                            .child(
                                                Pill::new(changes_branch).compact().max_w(SIDEBAR),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(SPACE_2))
                                    .py(px(SPACE_2))
                                    .px(px(ui::scrollbar::WIDTH))
                                    .border_b_1()
                                    .border_color(hsla(p.line))
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w(px(0.))
                                            .child(self.changes_filter.clone()),
                                    )
                                    .children(filtering.then(|| {
                                        Button::new("clear-changes-filter", "")
                                            .tooltip("Clear filter")
                                            .icon(IconName::Close)
                                            .ghost()
                                            .compact()
                                            .on_click(move |_, _, cx| {
                                                clear_filter.update(cx, |view, cx| {
                                                    view.changes_filter.update(cx, |filter, cx| {
                                                        filter.set_text("", cx)
                                                    });
                                                });
                                            })
                                    }))
                                    .child(Segmented::new(
                                        "status-view-mode",
                                        vec!["File".into(), "Tree".into()],
                                        match status_mode {
                                            StatusViewMode::File => 0,
                                            StatusViewMode::Tree => 1,
                                        },
                                        move |index, _, cx| {
                                            switch_mode.update(cx, |view, cx| {
                                                let next = if index == 0 {
                                                    StatusViewMode::File
                                                } else {
                                                    StatusViewMode::Tree
                                                };
                                                if view.status_mode != next {
                                                    view.status_mode = next;
                                                    cx.notify();
                                                }
                                            });
                                        },
                                    )),
                            )
                            .child(
                                div().flex().flex_1().min_h(px(0.)).py(px(SPACE_1)).child(
                                    StatusTree::new(rows, selected, move |action, _, cx| {
                                        this.update(cx, |this, cx| this.tree_action(action, cx))
                                    })
                                    .empty_title(if summary_reading {
                                        "Loading changes"
                                    } else if filtering {
                                        "No matching files"
                                    } else {
                                        "Working tree clean"
                                    })
                                    .empty_hint(
                                        if summary_reading {
                                            "Reading repository status…"
                                        } else if filtering {
                                            "No changed files match the filter."
                                        } else {
                                            "Modified, staged, and untracked files appear here."
                                        },
                                    ),
                                ),
                            )
                            .child(self.commit.clone()),
                    )
                    .child(ResizeHandle::new(
                        "changes-pane-resize",
                        self.changes_w,
                        CHANGES_W,
                        CHANGES_MIN,
                        CHANGES_MAX,
                        ResizeEdge::Right,
                        move |width, _, cx| {
                            resize_changes.update(cx, |view, cx| {
                                view.changes_w = width;
                                view.save_ui(cx);
                                cx.notify();
                            });
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w(px(0.))
                            .child(div().flex().flex_1().min_h(px(0.)).child(self.diff.clone())),
                    )
                    .children(file_menu)
            }
        }
        .min_w(px(0.));

        // Quiet left navigation & refs rail on bg-app (Linear workspace pattern).
        let nav_items: [(Page, &str, IconName, Option<String>); 3] = [
            (
                Page::Changes,
                "Changes",
                IconName::Changes,
                (!changes_badge.is_empty()).then_some(changes_badge),
            ),
            (Page::History, "History", IconName::History, None),
            (
                Page::PullRequests,
                "Pull requests",
                IconName::PullRequest,
                None,
            ),
        ];
        let mut nav_list = div()
            .flex()
            .flex_col()
            .flex_none()
            .gap(px(SPACE_1 / 2.0))
            .px(px(SPACE_2))
            .pt(px(SPACE_2));
        for (index, (target, label, icon, badge)) in nav_items.into_iter().enumerate() {
            let active = self.page == target;
            let switch = cx.entity();
            let id = ElementId::from(("repo-rail-nav", index));
            let handle = focus::handle(&id, window, cx);
            let hover_bg = hsla(p.bg_hover);
            let hover_ink = hsla(p.ink);
            let mut item = div()
                .id(id)
                .role(Role::Tab)
                .aria_selected(active)
                .track_focus(&handle)
                .tab_stop(true)
                .flex()
                .items_center()
                .gap(px(SPACE_2))
                .h(px(ROW_LIST))
                .px(px(SPACE_2))
                .rounded(px(RADIUS_MD))
                .text_style(&TEXT_BODY_MEDIUM, cx)
                .text_color(hsla(if active { p.ink } else { p.ink_muted }))
                .cursor_pointer()
                .focus_visible(move |style| focus::inset_ring(style, ring))
                .on_click(move |_, _, cx| {
                    switch.update(cx, |view, cx| view.show(target, cx));
                })
                .child(
                    Icon::new(icon)
                        .small()
                        .color(if active { p.accent } else { p.ink_muted }),
                )
                .child(div().flex_1().min_w(px(0.)).truncate().child(label))
                .children(badge.map(|count| {
                    div()
                        .flex_none()
                        .px(px(SPACE_1))
                        .rounded(px(RADIUS_SM))
                        .bg(hsla(if active { p.accent_soft } else { p.bg_raised }))
                        .text_style(&TEXT_SMALL, cx)
                        .font_weight(FontWeight(500.0))
                        .text_color(hsla(if active { p.accent } else { p.ink_muted }))
                        .child(count)
                }));
            item = if active {
                item.bg(hsla(p.bg_raised))
            } else {
                item.hover(move |style| style.bg(hover_bg).text_color(hover_ink))
            };
            nav_list = nav_list.child(item);
        }

        // The footer exists only while there is something to undo.
        let rail_footer = undo_label.map(|label| {
            let id = ElementId::from("repo-rail-undo");
            let handle = focus::handle(&id, window, cx);
            let hover_bg = hsla(p.bg_hover);
            let hover_ink = hsla(p.ink);
            let text: SharedString = format!("Undo {label}").into();
            div()
                .flex_none()
                .p(px(SPACE_2))
                .border_t_1()
                .border_color(hsla(p.line))
                .child(
                    div()
                        .id(id)
                        .role(Role::Button)
                        .aria_label(text.clone())
                        .track_focus(&handle)
                        .tab_stop(true)
                        .flex()
                        .items_center()
                        .gap(px(SPACE_2))
                        .h(px(ROW_LIST))
                        .px(px(SPACE_2))
                        .rounded(px(RADIUS_MD))
                        .text_style(&TEXT_BODY_MEDIUM, cx)
                        .text_color(hsla(p.ink_muted))
                        .cursor_pointer()
                        .hover(move |style| style.bg(hover_bg).text_color(hover_ink))
                        .focus_visible(move |style| focus::inset_ring(style, ring))
                        .on_click(move |_, _, cx| undo.update(cx, |view, cx| view.undo(cx)))
                        .child(Icon::new(IconName::Undo).small().color(p.ink_muted))
                        .child(div().flex_1().min_w(px(0.)).truncate().child(text))
                        .child(
                            div()
                                .flex_none()
                                .px(px(SPACE_1))
                                .rounded(px(RADIUS_SM))
                                .border_1()
                                .border_color(hsla(p.line))
                                .text_style(&TEXT_SMALL, cx)
                                .text_color(hsla(p.ink_faint))
                                .child("Ctrl Z"),
                        ),
                )
        });

        let resize_sidebar = cx.entity();
        let sidebar = div()
            .flex()
            .flex_col()
            .flex_none()
            .w(px(self.sidebar_w))
            .max_w(gpui::relative(0.28))
            .bg(hsla(p.bg_app))
            .child(nav_list)
            // Whitespace, not a rule, separates the views from the refs.
            .child(div().flex_none().h(px(SPACE_3)))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h(px(0.))
                    .child(self.branches.clone()),
            )
            .children(rail_footer);
        let sidebar_handle = ResizeHandle::new(
            "repo-sidebar-resize",
            self.sidebar_w,
            SIDEBAR,
            SIDEBAR_MIN,
            SIDEBAR_MAX,
            ResizeEdge::Right,
            move |width, _, cx| {
                resize_sidebar.update(cx, |view, cx| {
                    view.sidebar_w = width;
                    view.save_ui(cx);
                    cx.notify();
                });
            },
        )
        .on_app_bg();

        // Elevated main workspace sheet inset on bg-app.
        let mut sheet = div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(px(0.))
            .min_w(px(0.))
            .mr(px(SPACE_2))
            .mb(px(SPACE_2))
            .rounded(px(RADIUS_LG))
            .border_1()
            .border_color(hsla(p.line))
            .bg(hsla(p.bg_panel))
            .overflow_hidden()
            .child(view_header)
            .child(self.sync_strip.clone())
            .children(banners)
            .child(body);
        if !sidebar_visible {
            sheet = sheet.ml(px(SPACE_2));
        }

        let (mouse_back, mouse_forward) = (cx.entity(), cx.entity());
        let mut root = div()
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Back),
                move |_, _, cx| mouse_back.update(cx, |view, cx| view.nav_back(cx)),
            )
            .on_mouse_down(
                MouseButton::Navigate(NavigationDirection::Forward),
                move |_, _, cx| mouse_forward.update(cx, |view, cx| view.nav_forward(cx)),
            )
            .flex()
            .flex_1()
            .min_h(px(0.))
            .min_w(px(0.))
            .bg(hsla(p.bg_app));
        if sidebar_visible {
            root = root.child(sidebar).child(sidebar_handle);
        }
        root.child(sheet)
    }
}
