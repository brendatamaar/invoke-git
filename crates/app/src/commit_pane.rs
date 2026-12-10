//! The commit inspector of the History page (task 19): what the selected
//! commit says and changed. It reads the commit and the sides of the chosen
//! file on a background thread; an answer for a commit or file that is no
//! longer the chosen one is dropped.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use std::rc::Rc;

use gpui::{
    AppContext, ClipboardItem, Context, Entity, EventEmitter, InteractiveElement, IntoElement,
    ParentElement, Pixels, Point, Render, Styled, Subscription, Task, Window, anchored, deferred,
    div, px,
};
use invoke_core::{Event, FileChange, Head, Oid, RepoPath, Snapshot};
use shell::InputsError;
use shell::commit_detail::{Change, CommitDetail as Detail, read_commit, read_commit_sides};
use shell::file_ops::PatchSource;
use shell::history::CommitId;
use tokens::TEXT_BODY;
use ui::components::{IconName, MenuItem, menu_label, menu_surface};
use ui::convert::hsla;
use ui::diff_rows::Layout as DiffLayout;
use ui::ref_labels::ref_labels;
use ui::time::{format_date_time, relative};
use ui::{
    Around, CommitDetail, CommitFile, CommitInfo, DiffContent, DiffEvent, DiffView, StageMode,
    TextStyleExt, ThemeExt, diff_view, short_hash, split_message,
};

use crate::file_insights::{FileMode, FileVersion};
use crate::file_menu::{Close, FileTarget, Report, file_menu_items};
use crate::rebase_view::rebase_target_allowed;
use crate::session::RepoSession;

pub struct InspectFile(pub FileVersion, pub FileMode);
impl EventEmitter<InspectFile> for CommitPane {}

pub struct StartRebase(pub Oid);
impl EventEmitter<StartRebase> for CommitPane {}

pub struct CloseCommit;
impl EventEmitter<CloseCommit> for CommitPane {}

pub struct OpenCommit(pub CommitId);
impl EventEmitter<OpenCommit> for CommitPane {}

pub(crate) fn rebase_menu_item(
    oid: Oid,
    session: &RepoSession,
    on_start: impl Fn(Oid, &mut gpui::App) + 'static,
) -> MenuItem {
    let allowed = matches!(
        &session.state.snapshot,
        Snapshot::Read { disk, .. } if rebase_target_allowed(disk, &oid)
    );
    let target = match session.state.snapshot.disk().map(|disk| &disk.head) {
        Some(Head::Branch { name, .. } | Head::Unborn(name)) => name.0.as_str(),
        _ => "current branch",
    };
    let commit = ui::short_hash(oid.as_hex());
    MenuItem::new(
        "interactive-rebase-onto",
        IconName::Rebase,
        "Interactive rebase",
    )
    .description(format!("Rebase {target} onto {commit}"))
    .disabled(!allowed)
    .on_click(move |_, _, cx| on_start(oid.clone(), cx))
}

pub(crate) fn replay_menu_items(
    oid: Oid,
    session: &RepoSession,
    send: impl Fn(Event, &mut gpui::App) + Clone + 'static,
) -> [MenuItem; 2] {
    let clean = matches!(
        &session.state.snapshot,
        Snapshot::Read { disk, .. } if disk.phase == invoke_core::Phase::Clean
    );
    let target = match session.state.snapshot.disk().map(|disk| &disk.head) {
        Some(Head::Branch { name, .. } | Head::Unborn(name)) => name.0.as_str(),
        _ => "HEAD",
    };
    let commit = ui::short_hash(oid.as_hex());
    [
        (
            "cherry-pick-commit",
            IconName::CherryPick,
            "Cherry-pick",
            format!("Apply {commit} onto {target}"),
            Event::CherryPickRequested(oid.clone()),
        ),
        (
            "revert-commit",
            IconName::Undo,
            "Revert",
            format!("Undo {commit} on {target}"),
            Event::RevertRequested(oid),
        ),
    ]
    .map(|(id, icon, label, desc, event)| {
        let send = send.clone();
        MenuItem::new(id, icon, label)
            .description(desc)
            .disabled(!clean)
            .on_click(move |_, _, cx| send(event.clone(), cx))
    })
}

/// Phases are an enum: a pane that is loading has no commit to show.
enum Phase {
    Nothing,
    Loading,
    Ready {
        info: Box<CommitInfo>,
        selected: Option<usize>,
    },
    Failed(String),
}

pub struct CommitPane {
    session: Entity<RepoSession>,
    diff: Entity<DiffView>,
    phase: Phase,
    /// The commit asked for last; answers for another are dropped.
    wanted: Option<CommitId>,
    /// Numbers each file load.
    request: u64,
    actions_menu_open: bool,
    hash_menu_open: bool,
    files_collapsed: bool,
    copied_hash: bool,
    /// The right-click menu of a changed file: its row and where it opened.
    file_menu: Option<(usize, Point<Pixels>)>,
    /// What went wrong in a file-menu action.
    notice: Option<String>,
    _copy_reset: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

fn now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn file_change(change: Change) -> FileChange {
    match change {
        Change::Added => FileChange::Added,
        Change::Modified => FileChange::Modified,
        Change::Deleted => FileChange::Deleted,
        Change::TypeChanged => FileChange::TypeChanged,
    }
}

/// What the panel prints for `detail`.
pub fn info_of(detail: &Detail) -> CommitInfo {
    info_of_at(detail, now_seconds())
}

fn info_of_at(detail: &Detail, now: i64) -> CommitInfo {
    let (subject, body) = split_message(&detail.message);
    CommitInfo {
        hash: detail.id.clone().into(),
        subject: subject.into(),
        body: body.into(),
        author: detail.author.clone().into(),
        date: format_date_time(detail.seconds, detail.offset).into(),
        relative_date: relative(now, detail.seconds).into(),
        parents: detail.parents.iter().map(|p| p.clone().into()).collect(),
        refs: Vec::new(),
        files: detail
            .files
            .iter()
            .map(|file| CommitFile {
                path: file.path.clone().into(),
                change: file_change(file.change),
            })
            .collect(),
    }
}

impl CommitPane {
    pub fn new(session: Entity<RepoSession>, cx: &mut Context<Self>) -> Self {
        let diff = cx.new(|_| {
            DiffView::new()
                .with_file_insights()
                .with_allow_split(true)
                .with_layout(DiffLayout::Unified)
                .with_around(Around::WholeFile)
        });
        let diff_sub = cx.subscribe(&diff, |this, _, event: &DiffEvent, cx| match event {
            DiffEvent::Blame => this.inspect_selected_file(FileMode::Blame, cx),
            DiffEvent::FileHistory => this.inspect_selected_file(FileMode::History, cx),
            _ => {}
        });
        Self {
            session,
            diff,
            phase: Phase::Nothing,
            wanted: None,
            request: 0,
            actions_menu_open: false,
            hash_menu_open: false,
            files_collapsed: false,
            copied_hash: false,
            file_menu: None,
            notice: None,
            _copy_reset: None,
            _subscriptions: vec![diff_sub],
        }
    }

    pub fn has_commit(&self) -> bool {
        self.wanted.is_some()
    }

    pub fn has_open_file(&self) -> bool {
        matches!(
            self.phase,
            Phase::Ready {
                selected: Some(_),
                ..
            }
        )
    }

    pub fn open_commit_summary(&self) -> Option<(String, String)> {
        let Phase::Ready { info, .. } = &self.phase else {
            return None;
        };
        Some((short_hash(&info.hash).to_owned(), info.subject.to_string()))
    }

    pub fn diff_view(&self) -> Entity<DiffView> {
        self.diff.clone()
    }

    pub fn close_file(&mut self, cx: &mut Context<Self>) {
        if let Phase::Ready { selected, .. } = &mut self.phase
            && selected.take().is_some()
        {
            self.request += 1;
            cx.notify();
        }
    }

    fn inspect_selected_file(&self, mode: FileMode, cx: &mut Context<Self>) {
        let Phase::Ready { info, selected } = &self.phase else {
            return;
        };
        let Some(file) = selected.and_then(|ix| info.files.get(ix)) else {
            return;
        };
        let revision = if matches!(file.change, FileChange::Deleted) {
            let Some(parent) = info.parents.first() else {
                return;
            };
            parent.to_string()
        } else {
            info.hash.to_string()
        };
        cx.emit(InspectFile(
            FileVersion {
                path: file.path.to_string(),
                revision: Some(revision),
            },
            mode,
        ));
    }

    fn copy_hash(&mut self, hash: String, cx: &mut Context<Self>) {
        self.hash_menu_open = false;
        cx.write_to_clipboard(ClipboardItem::new_string(hash));
        self.copied_hash = true;
        cx.notify();
        self._copy_reset = Some(cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1200))
                .await;
            this.update(cx, |pane, cx| {
                pane.copied_hash = false;
                cx.notify();
            })
            .ok();
        }));
    }

    pub fn dismiss_overlay(&mut self, cx: &mut Context<Self>) -> bool {
        if self.file_menu.take().is_some() {
            cx.notify();
            return true;
        }
        if self.hash_menu_open {
            self.hash_menu_open = false;
            cx.notify();
            return true;
        }
        if self.actions_menu_open {
            self.actions_menu_open = false;
            cx.notify();
            return true;
        }
        false
    }

    /// Shows `id` (or nothing).
    pub fn show(&mut self, id: Option<CommitId>, cx: &mut Context<Self>) {
        if id == self.wanted && !matches!(self.phase, Phase::Failed(_)) {
            return;
        }
        self.wanted = id;
        self.request += 1;
        self.actions_menu_open = false;
        self.hash_menu_open = false;
        self.copied_hash = false;
        let Some(id) = id else {
            self.phase = Phase::Nothing;
            cx.notify();
            return;
        };
        self.phase = Phase::Loading;
        self.diff
            .update(cx, |diff, cx| diff.set_content(DiffContent::Loading, cx));
        cx.notify();
        let paths = self.session.read(cx).discovered.paths.clone();
        cx.spawn(async move |this, cx| {
            let read = cx
                .background_executor()
                .spawn(async move { read_commit(&paths, &id) })
                .await;
            this.update(cx, |this, cx| {
                if this.wanted != Some(id) {
                    return;
                }
                match read {
                    Ok(detail) => {
                        let info = info_of(&detail);
                        this.phase = Phase::Ready {
                            info: Box::new(info),
                            selected: None,
                        };
                    }
                    Err(error) => {
                        this.phase = Phase::Failed(format!("Could not read the commit: {error}"))
                    }
                }
                cx.notify();
            })
            .ok();
        })
        .detach();
    }

    fn select_file(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Phase::Ready { selected, info } = &mut self.phase {
            if index >= info.files.len() {
                return;
            }
            if *selected == Some(index) {
                *selected = None;
                self.request += 1;
                cx.notify();
                return;
            }
            *selected = Some(index);
        } else {
            return;
        }
        self.diff
            .update(cx, |diff, cx| diff.set_content(DiffContent::Loading, cx));
        self.load_file(index, cx);
        cx.notify();
    }

    /// Reads, diffs and highlights file `index` of the shown commit.
    fn load_file(&mut self, index: usize, cx: &mut Context<Self>) {
        let (Some(id), Phase::Ready { info, .. }) = (self.wanted, &self.phase) else {
            return;
        };
        let Some(file) = info.files.get(index) else {
            return;
        };
        let path = RepoPath(file.path.to_string());
        self.request += 1;
        let request = self.request;
        let paths = self.session.read(cx).discovered.paths.clone();
        cx.spawn(async move |this, cx| {
            let loaded = cx
                .background_executor()
                .spawn({
                    let path = path.clone();
                    async move {
                        match read_commit_sides(&paths, &id, &path) {
                            Ok(sides) => Ok(diff_view::compute(
                                &path.0,
                                sides.old.as_deref().unwrap_or(""),
                                sides.new.as_deref().unwrap_or(""),
                            )),
                            Err(InputsError::NotText(reason)) => {
                                Err(format!("{reason}. There is no text diff to show."))
                            }
                            Err(InputsError::Moved) => {
                                Err("The repository changed. Try again.".into())
                            }
                            Err(InputsError::Read(error)) => {
                                Err(format!("Could not read {}: {error}", path.0))
                            }
                        }
                    }
                })
                .await;
            let file_path = path.0.clone();
            let texts = this
                .update(cx, |this, cx| {
                    if this.request != request {
                        return None;
                    }
                    match loaded {
                        Ok(data) => {
                            let texts = (data.diff.old.clone(), data.diff.new.clone());
                            this.diff.update(cx, |diff, cx| {
                                diff.set_content(DiffContent::Text(Box::new(data)), cx)
                            });
                            Some(texts)
                        }
                        Err(message) => {
                            this.diff.update(cx, |diff, cx| {
                                diff.set_content(
                                    DiffContent::FileMessage {
                                        path: file_path.into(),
                                        text: message.into(),
                                        mode: StageMode::ReadOnly,
                                    },
                                    cx,
                                )
                            });
                            None
                        }
                    }
                })
                .ok()
                .flatten();
            let Some((old, new)) = texts else { return };
            let name = path.0.clone();
            let spans = cx
                .background_executor()
                .spawn(async move { diff_view::highlight_sides(&name, &old, &new) })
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
}

impl Render for CommitPane {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = cx.palette();
        let message = |text: String, cx: &mut Context<Self>| {
            div()
                .flex()
                .size_full()
                .items_center()
                .justify_center()
                .p(px(tokens::SPACE_4))
                .bg(hsla(p.bg_panel))
                .text_style(&TEXT_BODY, cx)
                .text_color(hsla(p.ink_muted))
                .child(text)
                .into_any_element()
        };
        match &self.phase {
            Phase::Nothing => message("Select a commit to see what it changed.".into(), cx),
            Phase::Loading => message("Reading the commit…".into(), cx),
            Phase::Failed(error) => message(error.clone(), cx),
            Phase::Ready { info, selected } => {
                let mut info = (**info).clone();
                if let Some(disk) = self.session.read(cx).state.snapshot.disk() {
                    let labels = ref_labels(&disk.refs, &disk.head);
                    info.refs = labels.get(info.hash.as_ref()).cloned().unwrap_or_default();
                }

                let this = cx.entity();
                let copy_ent = cx.entity();
                let close_ent = cx.entity();
                let toggle_menu_ent = cx.entity();
                let close_menu_ent = cx.entity();
                let files_ent = cx.entity();
                let parent_ent = cx.entity();
                let hash = info.hash.to_string();
                let session = self.session.clone();

                let menu_actions = Oid::from_hex(&hash).ok().map(|oid| {
                    let rebase_ent = cx.entity();
                    let replay_ent = cx.entity();
                    let rebase =
                        rebase_menu_item(oid.clone(), self.session.read(cx), move |id, cx| {
                            rebase_ent.update(cx, |pane, cx| {
                                pane.actions_menu_open = false;
                                cx.emit(StartRebase(id));
                                cx.notify();
                            });
                        });
                    replay_menu_items(oid, self.session.read(cx), move |event, cx| {
                        replay_ent.update(cx, |pane, cx| {
                            pane.actions_menu_open = false;
                            cx.notify();
                        });
                        session.update(cx, |session, cx| session.deliver(event, cx));
                    })
                    .into_iter()
                    .chain(std::iter::once(rebase))
                });

                let menu_ent = cx.entity();
                let file_menu = self.file_menu.and_then(|(index, position)| {
                    let path = info.files.get(index)?.path.to_string();
                    let session = self.session.read(cx);
                    let (paths, git) = (session.discovered.paths.clone(), session.git.clone());
                    let editor = crate::settings::load().external_editor;
                    let target = FileTarget {
                        path: path.clone(),
                        untracked: false,
                        source: PatchSource::Commit(hash.clone()),
                    };
                    let (reporter, closer, outside) = (cx.entity(), cx.entity(), cx.entity());
                    let report: Report = Rc::new(move |error, cx| {
                        reporter.update(cx, |pane, cx| {
                            pane.notice = Some(error);
                            cx.notify();
                        })
                    });
                    let close: Close = Rc::new(move |cx| {
                        closer.update(cx, |pane, cx| {
                            pane.file_menu = None;
                            cx.notify();
                        })
                    });
                    let items = file_menu_items(&target, &paths, &git, &editor, report, close);
                    let name = path.rsplit('/').next().unwrap_or(&path).to_owned();
                    Some(
                        deferred(
                            anchored()
                                .position(position)
                                .snap_to_window_with_margin(ui::menu_window_margin())
                                .child(
                                    menu_surface("commit-file-menu", tokens::SIDEBAR, cx)
                                        .on_mouse_down_out(move |_, _, cx| {
                                            outside.update(cx, |pane, cx| {
                                                pane.file_menu = None;
                                                cx.notify();
                                            })
                                        })
                                        .child(menu_label(name, cx))
                                        .children(items),
                                ),
                        )
                        .into_any_element(),
                    )
                });
                let notice = self.notice.clone().map(|text| {
                    div()
                        .absolute()
                        .left(px(tokens::SPACE_2))
                        .right(px(tokens::SPACE_2))
                        .bottom(px(tokens::SPACE_2))
                        .text_style(&tokens::TEXT_SMALL, cx)
                        .text_color(hsla(p.danger))
                        .child(text)
                });

                let short_hash = ui::short_hash(&hash).to_owned();
                let copy_short_ent = copy_ent.clone();
                let toggle_hash_ent = copy_ent.clone();
                let close_hash_ent = copy_ent.clone();
                let detail = CommitDetail::new(
                    info,
                    *selected,
                    move |index, _, cx| this.update(cx, |pane, cx| pane.select_file(index, cx)),
                    move |_, cx| {
                        copy_ent.update(cx, |pane, cx| pane.copy_hash(hash.clone(), cx));
                    },
                )
                .copied_hash(self.copied_hash)
                .hash_menu(
                    self.hash_menu_open,
                    move |_, cx| {
                        toggle_hash_ent.update(cx, |pane, cx| {
                            pane.hash_menu_open = !pane.hash_menu_open;
                            pane.actions_menu_open = false;
                            cx.notify();
                        });
                    },
                    move |_, cx| {
                        close_hash_ent.update(cx, |pane, cx| {
                            pane.hash_menu_open = false;
                            cx.notify();
                        });
                    },
                    move |_, cx| {
                        copy_short_ent
                            .update(cx, |pane, cx| pane.copy_hash(short_hash.clone(), cx));
                    },
                )
                .on_close(move |_, cx| {
                    close_ent.update(cx, |_, cx| cx.emit(CloseCommit));
                })
                .actions_menu(
                    self.actions_menu_open,
                    move |_, cx| {
                        toggle_menu_ent.update(cx, |pane, cx| {
                            pane.actions_menu_open = !pane.actions_menu_open;
                            cx.notify();
                        });
                    },
                    move |_, cx| {
                        close_menu_ent.update(cx, |pane, cx| {
                            pane.actions_menu_open = false;
                            cx.notify();
                        });
                    },
                    menu_actions.into_iter().flatten(),
                )
                .files_collapsed(self.files_collapsed, move |_, cx| {
                    files_ent.update(cx, |pane, cx| {
                        pane.files_collapsed = !pane.files_collapsed;
                        cx.notify();
                    });
                })
                .on_select_parent(move |parent, _, cx| {
                    if let Ok(id) = CommitId::from_hex(parent.as_bytes()) {
                        parent_ent.update(cx, |_, cx| cx.emit(OpenCommit(id)));
                    }
                })
                .on_file_menu(move |index, position, _, cx| {
                    menu_ent.update(cx, |pane, cx| {
                        pane.notice = None;
                        pane.file_menu = Some((index, position));
                        cx.notify();
                    });
                });
                div()
                    .relative()
                    .size_full()
                    .child(detail)
                    .children(file_menu)
                    .children(notice)
                    .into_any_element()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use shell::commit_detail::ChangedFile;

    fn detail() -> Detail {
        Detail {
            id: "0123456789abcdef0123456789abcdef01234567".into(),
            parents: vec!["aaaaaaa1111".into(), "bbbbbbb2222".into()],
            author: "Ada".into(),
            email: "ada@example.com".into(),
            seconds: 1_709_608_830,
            offset: 7 * 3600,
            message: "Fix the thing\n\nIt was broken.\n".into(),
            files: vec![
                ChangedFile {
                    path: "a.rs".into(),
                    change: Change::Added,
                },
                ChangedFile {
                    path: "b.rs".into(),
                    change: Change::TypeChanged,
                },
            ],
        }
    }

    #[test]
    fn the_panel_prints_what_the_commit_says() {
        let info = info_of_at(&detail(), 1_709_608_830 + 600);
        assert_eq!(info.subject.as_ref(), "Fix the thing");
        assert_eq!(info.body.as_ref(), "It was broken.");
        assert_eq!(info.date.as_ref(), "2024-03-05 10:20 +07:00");
        assert_eq!(info.relative_date.as_ref(), "10m ago");
        assert!(info.is_merge());
        assert_eq!(info.parents.len(), 2);
        assert_eq!(info.files[0].change, FileChange::Added);
        assert_eq!(info.files[1].change, FileChange::TypeChanged);
        assert_eq!(info.files[1].path.as_ref(), "b.rs");
    }
}
