//! The History page of a repo tab: the commit graph beside the commit
//! inspector. It starts the history walk on a background thread, feeds the
//! pages to the graph view, reads the subject, author and date of the rows on
//! screen when the view asks, and starts the walk again when the refs or
//! `HEAD` change (a refresh keeps the old graph on screen until the first new
//! page arrives).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use gpui::{
    AppContext, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, Styled, Subscription, Task, Window, anchored, deferred,
    div, px,
};
use invoke_core::{BranchName, Event, Head, Oid, RefName, RefsSnapshot, ResetMode, Snapshot};
use shell::history::{CommitId, CommitMeta, HistoryEvent, HistoryScope, read_meta, walk_scoped};
use tokens::{RADIUS_SM, ROW_DIFF, SPACE_1, SPACE_2, SPACE_3, TEXT_CODE_SMALL, TEXT_SMALL};
use ui::convert::hsla;
use ui::time::relative;
use ui::{
    Button, Divider, GraphEvent, GraphView, IconName, MenuItem, PANE_BAR_H, ResizeEdge,
    ResizeHandle, RowMeta, Segmented, TextStyleExt, ThemeExt, menu_label, menu_surface,
    ref_labels::ref_labels,
};

use ui::graph_view::RowLabel;
use ui::ref_labels::LabelKind;

use crate::branch_panel::{checkout_remote, local_name_of};
use crate::commit_pane::{
    CloseCommit, CommitPane, InspectFile, OpenCommit, StartRebase, rebase_menu_item,
    replay_menu_items,
};
use crate::commit_search::{CommitSearch, CommitSelected};
use crate::file_actions::commit_web_url;
use crate::session::RepoSession;

#[path = "history_ops.rs"]
mod ops;
use ops::Modal;

pub enum HistoryUiEvent {
    Changes,
    Recovery,
    LayoutChanged,
    /// "Create Branch Here": the branch form, starting at this commit.
    CreateBranchAt(Oid),
    /// "Create Tag Here": the tag form, tagging this commit.
    CreateTagAt(Oid),
}

/// The width of the commit detail beside the graph.
const DETAIL_W: f32 = tokens::SIDEBAR + tokens::SPACE_8 * 3.0;
const DETAIL_MIN: f32 = tokens::SIDEBAR + tokens::SPACE_4;
const DETAIL_MAX: f32 = tokens::DIALOG;

pub struct HistoryPane {
    session: Entity<RepoSession>,
    pub graph: Entity<GraphView<CommitId>>,
    detail: Entity<CommitPane>,
    search: Entity<CommitSearch>,
    cancel: Arc<AtomicBool>,
    started: bool,
    last_refs: Option<(Head, RefsSnapshot)>,
    row_menu: Option<(Oid, Point<Pixels>)>,
    /// The remote URL read when the row menu opened, for "Open on forge".
    row_remote: Option<String>,
    detail_w: f32,
    scope: HistoryScope,
    more_menu_open: bool,
    /// The dialog over the page: hard-reset confirmation, a write's outcome
    /// or the comparison with HEAD.
    modal: Option<Modal>,
    _walk: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<InspectFile> for HistoryPane {}
impl EventEmitter<StartRebase> for HistoryPane {}
impl EventEmitter<HistoryUiEvent> for HistoryPane {}

/// What a row shows for `meta`, with a unified relative date to `now`.
pub fn row_meta(meta: &CommitMeta, now: i64) -> RowMeta {
    RowMeta {
        subject: meta.subject.clone().into(),
        author: meta.author.clone().into(),
        co_authors: meta.co_authors.iter().cloned().map(Into::into).collect(),
        date: relative(now, meta.seconds).into(),
    }
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

impl HistoryPane {
    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let graph = cx.new(|_| GraphView::<CommitId>::new());
        let detail = cx.new(|cx| CommitPane::new(session.clone(), cx));
        let paths = session.read(cx).discovered.paths.clone();
        let search = cx.new(|cx| CommitSearch::new(paths, cx));
        let subscriptions = vec![
            cx.subscribe(&search, |this, _, event: &CommitSelected, cx| {
                this.set_scope(HistoryScope::AllRefs, cx);
                this.open_commit(event.0, cx)
            }),
            cx.subscribe(&detail, |_, _, event: &InspectFile, cx| {
                cx.emit(InspectFile(event.0.clone(), event.1));
            }),
            cx.subscribe(&detail, |_, _, event: &StartRebase, cx| {
                cx.emit(StartRebase(event.0.clone()));
            }),
            cx.subscribe(&detail, |this, _, _: &CloseCommit, cx| {
                this.close_detail(cx);
            }),
            cx.subscribe(&detail, |this, _, event: &OpenCommit, cx| {
                this.open_commit(event.0, cx);
            }),
            cx.observe(&detail, |_, _, cx| cx.notify()),
            cx.subscribe(&graph, |this, graph, event: &GraphEvent, cx| match event {
                GraphEvent::NeedMeta(range) => this.load_meta(range.clone(), cx),
                GraphEvent::Selected(row) => {
                    this.row_menu = None;
                    let id = graph.read(cx).id_at(*row).copied();
                    this.detail.update(cx, |detail, cx| detail.show(id, cx));
                    cx.notify();
                }
                GraphEvent::OpenWorkingChanges => {
                    this.row_menu = None;
                    cx.emit(HistoryUiEvent::Changes);
                }
                GraphEvent::CheckoutLabel { label, .. } => {
                    this.row_menu = None;
                    let event = this
                        .last_refs
                        .as_ref()
                        .and_then(|(_, refs)| label_action(label, refs).1);
                    if let Some(event) = event {
                        this.session
                            .update(cx, |session, cx| session.deliver(event, cx));
                    }
                    cx.notify();
                }
                GraphEvent::RowMenu { row, position } => {
                    let session = this.session.read(cx);
                    this.row_remote =
                        shell::file_ops::remote_url(&session.git, &session.discovered.paths);
                    this.row_menu = graph
                        .read(cx)
                        .id_at(*row)
                        .and_then(|id| Oid::from_hex(&id.to_string()).ok())
                        .map(|oid| (oid, *position));
                    cx.notify();
                }
            }),
            cx.observe(&session, |this, _, cx| this.session_changed(cx)),
            // The Find field is drawn in this pane's header.
            cx.observe(&search, |_, _, cx| cx.notify()),
        ];
        Self {
            session,
            graph,
            detail,
            search,
            cancel: Arc::new(AtomicBool::new(false)),
            started: false,
            last_refs: None,
            row_menu: None,
            row_remote: None,
            detail_w: DETAIL_W,
            scope: HistoryScope::AllRefs,
            more_menu_open: false,
            modal: None,
            _walk: None,
            _subscriptions: subscriptions,
        }
    }

    pub fn detail_width(&self) -> f32 {
        self.detail_w
    }

    pub fn set_detail_width(&mut self, width: f32, cx: &mut Context<Self>) {
        self.detail_w = width.clamp(DETAIL_MIN, DETAIL_MAX);
        cx.notify();
    }

    fn close_detail(&mut self, cx: &mut Context<Self>) {
        self.graph.update(cx, |graph, cx| graph.clear_selection(cx));
        self.detail.update(cx, |detail, cx| detail.show(None, cx));
        cx.notify();
    }

    pub fn reset_layout(&mut self, cx: &mut Context<Self>) {
        self.set_detail_width(DETAIL_W, cx);
    }

    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.modal.take().is_some() {
            cx.notify();
            return true;
        }
        if self.row_menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.more_menu_open {
            self.more_menu_open = false;
            cx.notify();
            return true;
        }
        if self
            .detail
            .update(cx, |detail, cx| detail.dismiss_overlay(cx))
        {
            return true;
        }
        if self.detail.read(cx).has_open_file() {
            self.detail.update(cx, |detail, cx| detail.close_file(cx));
            cx.notify();
            return true;
        }
        if self.detail.read(cx).has_commit() {
            self.close_detail(cx);
            return true;
        }
        false
    }

    fn set_scope(&mut self, scope: HistoryScope, cx: &mut Context<Self>) {
        if self.scope != scope {
            self.scope = scope;
            self.start_walk(true, cx);
            cx.notify();
        }
    }

    fn head_id(&self, cx: &Context<Self>) -> Option<CommitId> {
        let head = &self.session.read(cx).state.snapshot.disk()?.head;
        match head {
            Head::Branch { oid, .. } | Head::Detached(oid) => {
                CommitId::from_hex(oid.as_hex().as_bytes()).ok()
            }
            Head::Unborn(_) => None,
        }
    }

    /// Ctrl+F: puts the cursor in the Find field in the header.
    pub fn focus_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.detail.update(cx, |detail, cx| detail.close_file(cx));
        self.search.update(cx, |search, cx| search.open(window, cx));
        cx.notify();
    }

    /// Scrolls to the commit `HEAD` is on and opens it in the inspector.
    pub fn jump_to_head(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.head_id(cx) {
            self.open_commit(id, cx);
        }
        cx.notify();
    }

    fn sync_working_changes(&self, cx: &mut Context<Self>) {
        let changes = self
            .session
            .read(cx)
            .state
            .snapshot
            .disk()
            .map_or(0, |disk| disk.status.entries.len());
        self.graph
            .update(cx, |graph, cx| graph.set_working_changes(changes, cx));
    }

    /// Starts the walk the first time the page is shown.
    pub fn ensure_started(&mut self, cx: &mut Context<Self>) {
        self.sync_working_changes(cx);
        if self.started {
            return;
        }
        self.started = true;
        self.sync_refs(cx);
        self.start_walk(false, cx);
    }

    pub fn open_commit(&mut self, id: CommitId, cx: &mut Context<Self>) {
        self.graph.update(cx, |graph, cx| graph.reveal(id, cx));
        self.detail
            .update(cx, |detail, cx| detail.show(Some(id), cx));
        cx.notify();
    }

    pub fn set_visible(&mut self, visible: bool, cx: &mut Context<Self>) {
        self.search
            .update(cx, |search, cx| search.set_visible(visible, cx));
        if !visible && self.row_menu.take().is_some() {
            cx.notify();
        }
    }

    /// The refs and `HEAD` of the newest read, if one has landed.
    fn refs(&self, cx: &Context<Self>) -> Option<(Head, RefsSnapshot)> {
        match &self.session.read(cx).state.snapshot {
            Snapshot::Read { disk, .. } => Some((disk.head.clone(), disk.refs.clone())),
            Snapshot::NotRead => None,
        }
    }

    /// Gives the graph its labels and the commit `HEAD` is on.
    fn sync_refs(&mut self, cx: &mut Context<Self>) {
        let Some((head, refs)) = self.refs(cx) else {
            return;
        };
        let head_id = match &head {
            Head::Branch { oid, .. } | Head::Detached(oid) => {
                CommitId::from_hex(oid.as_hex().as_bytes()).ok()
            }
            Head::Unborn(_) => None,
        };
        let labels = ref_labels(&refs, &head);
        self.last_refs = Some((head, refs));
        self.graph
            .update(cx, |graph, cx| graph.set_refs(labels, head_id, cx));
    }

    fn session_changed(&mut self, cx: &mut Context<Self>) {
        self.sync_working_changes(cx);
        self.detail.update(cx, |_, cx| cx.notify());
        cx.notify();
        if !self.started {
            return;
        }
        let Some(now) = self.refs(cx) else { return };
        if self.last_refs.as_ref() != Some(&now) {
            self.row_menu = None;
            self.sync_refs(cx);
            self.start_walk(true, cx);
            self.search.update(cx, |search, cx| search.refresh(cx));
        }
    }

    /// Walks the history on a background thread and feeds the graph.
    fn start_walk(&mut self, refresh: bool, cx: &mut Context<Self>) {
        self.cancel.store(true, Ordering::Relaxed);
        self.cancel = Arc::new(AtomicBool::new(false));
        let paths = self.session.read(cx).discovered.paths.clone();
        let cancel = self.cancel.clone();
        let inbox = walk_scoped(paths, None, self.scope, cancel.clone());
        self.graph.update(cx, |graph, cx| {
            if refresh {
                graph.begin_refresh();
            } else {
                graph.begin(cx);
            }
        });
        let graph = self.graph.clone();
        self._walk = Some(cx.spawn(async move |_, cx| {
            let mut inbox = inbox;
            loop {
                let (back, batch) = cx
                    .background_executor()
                    .spawn(async move {
                        let mut batch = Vec::new();
                        if let Ok(first) = inbox.recv() {
                            batch.push(first);
                            while batch.len() < 8 {
                                match inbox.try_recv() {
                                    Ok(next) => batch.push(next),
                                    Err(_) => break,
                                }
                            }
                        }
                        (inbox, batch)
                    })
                    .await;
                inbox = back;
                if batch.is_empty() || cancel.load(Ordering::Relaxed) {
                    break;
                }
                graph.update(cx, |graph, cx| {
                    for event in batch {
                        match event {
                            HistoryEvent::Started { .. } => {}
                            HistoryEvent::Page(page) => graph.push_page(&page, cx),
                            HistoryEvent::Done { commits } => graph.finish(commits, cx),
                            HistoryEvent::Failed(error) => graph.fail(error, cx),
                        }
                    }
                });
            }
        }));
    }

    /// Reads the metadata of rows `range` and hands it to the graph.
    fn load_meta(&mut self, range: std::ops::Range<usize>, cx: &mut Context<Self>) {
        let cancel = self.cancel.clone();
        let ids: Vec<CommitId> = {
            let graph = self.graph.read(cx);
            range
                .clone()
                .filter_map(|row| graph.id_at(row).copied())
                .collect()
        };
        let paths = self.session.read(cx).discovered.paths.clone();
        let graph = self.graph.clone();
        cx.spawn(async move |_, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { read_meta(&paths, &ids) })
                .await;
            let Ok(metas) = read else { return };
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let now = now_seconds();
            let rows: Vec<Option<RowMeta>> = metas
                .iter()
                .map(|meta| meta.as_ref().map(|m| row_meta(m, now)))
                .collect();
            graph.update(cx, |graph, cx| graph.set_meta(range.start, rows, cx));
        })
        .detach();
    }
}

/// What a label in the labels menu says it does, and the event it sends.
/// The current branch and tags do nothing (a tag would detach `HEAD`).
pub fn label_action(label: &RowLabel, refs: &RefsSnapshot) -> (String, Option<Event>) {
    match label.kind {
        LabelKind::Current => ("Checked out".into(), None),
        LabelKind::Local => (
            "Check out".into(),
            Some(Event::BranchSwitchRequested(BranchName(label.name.clone()))),
        ),
        LabelKind::Remote => {
            let Some(remote) = label.remote_ref.as_deref() else {
                return ("Remote branch".into(), None);
            };
            let local = local_name_of(remote);
            let words = if refs
                .refs
                .contains_key(&RefName(format!("refs/heads/{local}")))
            {
                format!("Check out local {local}")
            } else {
                format!("Check out as new local {local}")
            };
            (words, checkout_remote(remote, refs))
        }
        LabelKind::Tag => ("Tag".into(), None),
    }
}

impl Drop for HistoryPane {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Render for HistoryPane {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let detail_open = self.detail.read(cx).has_commit();
        let file_open = self.detail.read(cx).has_open_file();

        let menu = (!file_open)
            .then(|| self.row_menu.clone())
            .flatten()
            .map(|(oid, position)| {
                let pane = cx.entity().downgrade();
                let rebase_pane = cx.entity().downgrade();
                let copy_pane = cx.entity().downgrade();
                let full_hash = oid.as_hex().to_owned();
                let short = ui::short_hash(&full_hash).to_owned();
                let rebase =
                    rebase_menu_item(oid.clone(), self.session.read(cx), move |target, cx| {
                        rebase_pane
                            .update(cx, |pane, cx| {
                                pane.row_menu = None;
                                cx.emit(StartRebase(target));
                                cx.notify();
                            })
                            .ok();
                    });
                let (message_pane, forge_pane) = (copy_pane.clone(), copy_pane.clone());
                let forge_url = self
                    .row_remote
                    .as_deref()
                    .and_then(|remote| commit_web_url(remote, &full_hash));
                let message_text = {
                    let paths = self.session.read(cx).discovered.paths.clone();
                    let hash = full_hash.clone();
                    move || {
                        let id = CommitId::from_hex(hash.as_bytes()).ok()?;
                        shell::commit_detail::read_commit(&paths, &id)
                            .ok()
                            .map(|detail| detail.message.trim_end().to_owned())
                    }
                };
                let clean = matches!(
                    &self.session.read(cx).state.snapshot,
                    Snapshot::Read { disk, .. } if disk.phase == invoke_core::Phase::Clean
                        && !matches!(disk.head, Head::Unborn(_))
                );
                let reset_items: Vec<MenuItem> = [
                    (
                        "row-menu-reset-soft",
                        "Soft",
                        "Move the branch; keep index and files",
                        ResetMode::Soft,
                    ),
                    (
                        "row-menu-reset-mixed",
                        "Mixed",
                        "Move the branch; reset the index, keep files",
                        ResetMode::Mixed,
                    ),
                ]
                .into_iter()
                .map(|(id, label, description, mode)| {
                    let (target, pane) = (oid.clone(), copy_pane.clone());
                    MenuItem::new(id, IconName::Undo, label)
                        .description(description)
                        .disabled(!clean)
                        .on_click(move |_, _, cx| {
                            pane.update(cx, |pane, cx| {
                                pane.row_menu = None;
                                let event = Event::ResetRequested {
                                    target: target.clone(),
                                    mode,
                                };
                                pane.session
                                    .update(cx, |session, cx| session.deliver(event, cx));
                                cx.notify();
                            })
                            .ok();
                        })
                })
                .chain({
                    let (target, pane) = (oid.clone(), copy_pane.clone());
                    [
                        MenuItem::new("row-menu-reset-hard", IconName::Undo, "Hard…")
                            .description("Discards all uncommitted changes; cannot be undone")
                            .disabled(!clean)
                            .on_click(move |_, _, cx| {
                                pane.update(cx, |pane, cx| pane.ask_hard_reset(target.clone(), cx))
                                    .ok();
                            }),
                    ]
                })
                .collect();
                let here_items: Vec<MenuItem> = {
                    let (branch_oid, branch_pane) = (oid.clone(), copy_pane.clone());
                    let (tag_oid, tag_pane) = (oid.clone(), copy_pane.clone());
                    let (detach_oid, detach_pane) = (oid.clone(), copy_pane.clone());
                    let (compare_oid, compare_pane) = (oid.clone(), copy_pane.clone());
                    vec![
                        MenuItem::new(
                            "row-menu-checkout-detached",
                            IconName::Branch,
                            "Checkout commit (detached HEAD)",
                        )
                        .description("HEAD points at the commit, not a branch")
                        .disabled(!clean)
                        .on_click(move |_, _, cx| {
                            detach_pane
                                .update(cx, |pane, cx| {
                                    pane.checkout_detached(detach_oid.clone(), cx)
                                })
                                .ok();
                        }),
                        MenuItem::new(
                            "row-menu-compare-head",
                            IconName::Lines,
                            "Compare with HEAD",
                        )
                        .description("Files and diff from this commit to HEAD")
                        .on_click(move |_, _, cx| {
                            compare_pane
                                .update(cx, |pane, cx| pane.open_compare(compare_oid.clone(), cx))
                                .ok();
                        }),
                        MenuItem::new(
                            "row-menu-branch-here",
                            IconName::Branch,
                            "Create branch here…",
                        )
                        .on_click(move |_, _, cx| {
                            branch_pane
                                .update(cx, |pane, cx| {
                                    pane.row_menu = None;
                                    cx.emit(HistoryUiEvent::CreateBranchAt(branch_oid.clone()));
                                    cx.notify();
                                })
                                .ok();
                        }),
                        MenuItem::new("row-menu-tag-here", IconName::Tag, "Create tag here…")
                            .on_click(move |_, _, cx| {
                                tag_pane
                                    .update(cx, |pane, cx| {
                                        pane.row_menu = None;
                                        cx.emit(HistoryUiEvent::CreateTagAt(tag_oid.clone()));
                                        cx.notify();
                                    })
                                    .ok();
                            }),
                    ]
                };
                let items = replay_menu_items(oid, self.session.read(cx), move |event, cx| {
                    pane.update(cx, |pane, cx| {
                        pane.row_menu = None;
                        pane.session
                            .update(cx, |session, cx| session.deliver(event, cx));
                        cx.notify();
                    })
                    .ok();
                });
                deferred(
                    anchored()
                        .position(position)
                        .snap_to_window_with_margin(ui::menu_window_margin())
                        .child(
                            menu_surface("commit-row-menu", tokens::SIDEBAR + tokens::SPACE_4, cx)
                                .on_mouse_down_out(cx.listener(|pane, _, _, cx| {
                                    pane.row_menu = None;
                                    cx.notify();
                                }))
                                .child(menu_label("COMMIT ACTIONS", cx))
                                .children(items)
                                .child(rebase)
                                .child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()))
                                .child(menu_label("RESET CURRENT BRANCH TO HERE", cx))
                                .children(reset_items)
                                .child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()))
                                .children(here_items)
                                .child(div().py(px(SPACE_1 / 2.0)).child(Divider::horizontal()))
                                .child(
                                    MenuItem::new(
                                        "row-menu-copy-message",
                                        IconName::Copy,
                                        "Copy commit message",
                                    )
                                    .on_click(
                                        move |_, _, cx| {
                                            if let Some(text) = message_text() {
                                                cx.write_to_clipboard(ClipboardItem::new_string(
                                                    text,
                                                ));
                                            }
                                            message_pane
                                                .update(cx, |pane, cx| {
                                                    pane.row_menu = None;
                                                    cx.notify();
                                                })
                                                .ok();
                                        },
                                    ),
                                )
                                .child(
                                    MenuItem::new(
                                        "row-menu-open-forge",
                                        IconName::Cloud,
                                        "Open commit on forge",
                                    )
                                    .description(if forge_url.is_some() {
                                        "GitHub or GitLab in your browser"
                                    } else {
                                        "No GitHub or GitLab remote"
                                    })
                                    .disabled(forge_url.is_none())
                                    .on_click(
                                        move |_, _, cx| {
                                            if let Some(url) = &forge_url {
                                                cx.open_url(url);
                                            }
                                            forge_pane
                                                .update(cx, |pane, cx| {
                                                    pane.row_menu = None;
                                                    cx.notify();
                                                })
                                                .ok();
                                        },
                                    ),
                                )
                                .child(
                                    MenuItem::new(
                                        "row-menu-copy-hash",
                                        IconName::Copy,
                                        "Copy full hash",
                                    )
                                    .description(format!("Copy {short} to clipboard"))
                                    .on_click(
                                        move |_, _, cx| {
                                            cx.write_to_clipboard(ClipboardItem::new_string(
                                                full_hash.clone(),
                                            ));
                                            copy_pane
                                                .update(cx, |pane, cx| {
                                                    pane.row_menu = None;
                                                    cx.notify();
                                                })
                                                .ok();
                                        },
                                    ),
                                ),
                        ),
                )
            });

        let find = self.search.update(cx, |search, cx| search.input(cx));
        let has_head = self.head_id(cx).is_some();
        let more_menu = self.more_menu_open.then(|| {
            let close = cx.entity();
            let head = cx.entity();
            let recovery = cx.entity();
            deferred(
                menu_surface("history-more-menu", tokens::SIDEBAR, cx)
                    .absolute()
                    .top(px(PANE_BAR_H - SPACE_1))
                    .right(px(SPACE_2))
                    .on_mouse_down_out(move |_, _, cx| {
                        close.update(cx, |pane, cx| {
                            pane.more_menu_open = false;
                            cx.notify();
                        })
                    })
                    .child(
                        MenuItem::new("history-jump-head", IconName::Target, "Jump to HEAD")
                            .shortcut("Ctrl+H")
                            .disabled(!has_head)
                            .on_click(move |_, _, cx| {
                                head.update(cx, |pane, cx| {
                                    pane.more_menu_open = false;
                                    pane.jump_to_head(cx);
                                })
                            }),
                    )
                    .child(
                        MenuItem::new("history-recovery", IconName::Undo, "Recovery (reflog)…")
                            .description("Find commits and branches lost to a reset or rebase")
                            .on_click(move |_, _, cx| {
                                recovery.update(cx, |pane, cx| {
                                    pane.more_menu_open = false;
                                    cx.emit(HistoryUiEvent::Recovery);
                                    cx.notify();
                                })
                            }),
                    ),
            )
        });
        let scope_changed = cx.entity();
        let scope = Segmented::new(
            "history-scope",
            vec!["All refs".into(), "Current branch".into()],
            usize::from(self.scope == HistoryScope::Head),
            move |index, _, cx| {
                let scope = if index == 0 {
                    HistoryScope::AllRefs
                } else {
                    HistoryScope::Head
                };
                scope_changed.update(cx, |pane, cx| pane.set_scope(scope, cx));
            },
        );

        // Aligned 36px pane sub-header for the Graph pane (matches CommitDetail's 36px top bar).
        let graph_bar = div()
            .relative()
            .flex()
            .flex_none()
            .items_center()
            .h(px(PANE_BAR_H))
            .pl(px(SPACE_3))
            .pr(px(SPACE_2))
            .gap(px(SPACE_1 + 2.0))
            .bg(hsla(p.bg_panel))
            .border_b_1()
            .border_color(hsla(p.line))
            .child(scope)
            .child(div().flex_1().min_w(px(0.)))
            .child(find)
            .child(
                Button::new("history-more", "")
                    .icon(IconName::More)
                    .tooltip("More history actions")
                    .ghost()
                    .compact()
                    .square()
                    .on_click(cx.listener(|pane, _, _, cx| {
                        pane.more_menu_open = !pane.more_menu_open;
                        cx.notify();
                    })),
            )
            .children(more_menu);

        let center_col = if file_open {
            let close_detail = self.detail.clone();
            let summary = self.detail.read(cx).open_commit_summary();
            let mut file_bar = div()
                .flex()
                .flex_none()
                .items_center()
                .h(px(PANE_BAR_H))
                .pl(px(SPACE_2))
                .pr(px(SPACE_2))
                .gap(px(SPACE_2))
                .bg(hsla(p.bg_panel))
                .border_b_1()
                .border_color(hsla(p.line));
            if let Some((short, subject)) = summary {
                file_bar = file_bar
                    .child(
                        div()
                            .flex_none()
                            .flex()
                            .items_center()
                            .h(px(ROW_DIFF))
                            .px(px(SPACE_1 + 2.0))
                            .rounded(px(RADIUS_SM))
                            .bg(hsla(p.bg_raised))
                            .border_1()
                            .border_color(hsla(p.line))
                            .text_style(&TEXT_CODE_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(short),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(0.))
                            .truncate()
                            .text_style(&TEXT_SMALL, cx)
                            .text_color(hsla(p.ink_muted))
                            .child(subject),
                    );
            } else {
                file_bar = file_bar.child(div().flex_1().min_w(px(0.)));
            }
            file_bar = file_bar.child(
                Button::new("history-file-close", "")
                    .icon(IconName::Close)
                    .ghost()
                    .compact()
                    .square()
                    .tooltip("Close file viewer")
                    .on_click(move |_, _, cx| {
                        close_detail.update(cx, |detail, cx| detail.close_file(cx));
                    }),
            );

            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .child(file_bar)
                .child(
                    div()
                        .flex_1()
                        .min_h(px(0.))
                        .child(self.detail.read(cx).diff_view()),
                )
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(0.))
                .min_h(px(0.))
                .child(graph_bar)
                .child(self.search.clone())
                .child(div().flex_1().min_h(px(0.)).child(self.graph.clone()))
        };

        let mut root = div().flex().size_full().min_h(px(0.)).child(center_col);
        if detail_open {
            let resize_detail = cx.entity();
            root = root
                .child(ResizeHandle::new(
                    "history-detail-resize",
                    self.detail_w,
                    DETAIL_W,
                    DETAIL_MIN,
                    DETAIL_MAX,
                    ResizeEdge::Left,
                    move |width, _, cx| {
                        resize_detail.update(cx, |pane, cx| {
                            pane.set_detail_width(width, cx);
                            cx.emit(HistoryUiEvent::LayoutChanged);
                        });
                    },
                ))
                .child(
                    div()
                        .flex_none()
                        .w(px(self.detail_w))
                        .max_w(gpui::relative(0.45))
                        .child(self.detail.clone()),
                );
        }

        root.children(menu)
            .children(self.render_modal(window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_shows_its_date_relative_to_now() {
        let meta = CommitMeta {
            subject: "Fix it".into(),
            author: "Ada".into(),
            co_authors: vec!["Bo".into()],
            seconds: 1_000_000_000 - 12 * 60,
            offset: 0,
        };
        let row = row_meta(&meta, 1_000_000_000);
        assert_eq!(row.subject.as_ref(), "Fix it");
        assert_eq!(row.author.as_ref(), "Ada");
        assert_eq!(row.co_authors, ["Bo"]);
        assert_eq!(row.date.as_ref(), "12m ago");
    }

    #[test]
    fn each_label_offers_the_checkout_that_fits_it() {
        let oid = Oid::from_hex(&"a".repeat(40)).unwrap();
        let mut refs = RefsSnapshot::default();
        for name in [
            "refs/heads/main",
            "refs/remotes/origin/feat",
            "refs/tags/v1",
        ] {
            refs.refs.insert(RefName(name.into()), oid.clone());
        }
        let label = |kind, name: &str, remote_ref: Option<&str>| RowLabel {
            kind,
            name: name.into(),
            local: matches!(kind, LabelKind::Current | LabelKind::Local),
            remote: remote_ref.is_some(),
            remote_ref: remote_ref.map(Into::into),
        };
        // Checked out already, and a tag: nothing to run.
        assert_eq!(
            label_action(&label(LabelKind::Current, "main", None), &refs).1,
            None
        );
        assert_eq!(
            label_action(&label(LabelKind::Tag, "v1", None), &refs).1,
            None
        );
        // Another local branch: switch to it.
        assert_eq!(
            label_action(&label(LabelKind::Local, "dev", None), &refs).1,
            Some(Event::BranchSwitchRequested(BranchName("dev".into())))
        );
        // Only on origin: a new local branch at its commit.
        let (words, event) = label_action(
            &label(LabelKind::Remote, "feat", Some("origin/feat")),
            &refs,
        );
        assert_eq!(words, "Check out as new local feat");
        assert!(matches!(
            event,
            Some(Event::BranchCreateRequested { ref name, switch: true, .. }) if name == "feat"
        ));
    }

    #[test]
    fn labels_by_hex_match_the_ids_the_graph_prints() {
        // The graph looks labels up by `id.to_string()`: lower-case hex.
        let id = CommitId::from_hex(b"0123456789abcdef0123456789abcdef01234567").unwrap();
        assert_eq!(id.to_string(), "0123456789abcdef0123456789abcdef01234567");
    }
}
