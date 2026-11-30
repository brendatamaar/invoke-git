//! A repo's state in words: the header of an open repo tab. The formatting
//! is pure (state in, text out); only [`RepoSummary`] draws.

use gpui::{App, IntoElement, ParentElement, RenderOnce, SharedString, Styled, Window, div, px};
use invoke_core::{
    Freshness, Head, LockState, Phase, RebasePause, RepoState, Sequence, Snapshot, Tracking,
};
use tokens::{
    SIDEBAR, SPACE_1, SPACE_2, SPACE_3, TEXT_BODY, TEXT_BODY_MEDIUM, TEXT_SMALL, TOOLBAR,
};

use crate::components::{Banner, BannerKind, Divider, Icon, IconName, Pill};
use crate::convert::hsla;
use crate::text::TextStyleExt;
use crate::theme::ThemeExt;

/// What the header says about a repo, as plain text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// `main`, `Detached HEAD at 4f2a9c1` or `main (no commits yet)`.
    pub head: String,
    /// Upstream and divergence, or why no upstream is available.
    pub tracking: Option<String>,
    /// `Merging: 2 conflicts`, `Rebasing 3/7: 1 conflict`; none when clean.
    pub phase: Option<String>,
    /// Files with a change in the index, and with a change in the worktree.
    pub staged: usize,
    pub unstaged: usize,
    changed_files: usize,
    /// `Another git process is running`, when `index.lock` is held by one.
    pub lock: Option<String>,
    /// Nothing has been read yet.
    pub reading: bool,
    /// The newest read failed, so what is shown may be out of date.
    pub stale: bool,
}

const SHORT_OID: usize = 7;

fn plural(count: usize, one: &str, many: &str) -> String {
    format!("{count} {}", if count == 1 { one } else { many })
}

fn conflicts_text(unresolved: usize) -> String {
    if unresolved == 0 {
        String::new()
    } else {
        format!(": {}", plural(unresolved, "conflict", "conflicts"))
    }
}

fn sequence_text(sequence: Option<Sequence>) -> String {
    sequence.map_or_else(String::new, |sequence| {
        format!(" ({} left)", sequence.remaining)
    })
}

impl Summary {
    pub fn of(state: &RepoState) -> Self {
        let stale = matches!(state.reads.freshness, Freshness::Failed { .. });
        let Snapshot::Read { disk, .. } = &state.snapshot else {
            return Self {
                head: String::new(),
                tracking: None,
                phase: None,
                staged: 0,
                unstaged: 0,
                changed_files: 0,
                lock: None,
                reading: true,
                stale,
            };
        };
        let head = match &disk.head {
            Head::Branch { name, .. } => name.0.clone(),
            Head::Detached(oid) => {
                let hex = oid.as_hex();
                format!("Detached HEAD at {}", &hex[..SHORT_OID.min(hex.len())])
            }
            Head::Unborn(name) => format!("{} (no commits yet)", name.0),
        };
        let tracking = match &disk.head {
            Head::Branch { name, .. } | Head::Unborn(name) => disk
                .refs
                .upstreams
                .get(name)
                .map(|upstream| {
                    let remote = upstream
                        .name
                        .0
                        .strip_prefix("refs/remotes/")
                        .unwrap_or(&upstream.name.0);
                    match upstream.tracking {
                        Tracking::Gone => format!("Upstream {remote} is gone"),
                        Tracking::Apart { ahead, behind } => {
                            format!("{remote} · {ahead} to push · {behind} to pull")
                        }
                    }
                })
                .or_else(|| Some("No upstream".to_owned())),
            Head::Detached(_) => None,
        };
        let phase = match &disk.phase {
            Phase::Clean => None,
            Phase::Bisecting => Some("Bisecting".to_owned()),
            Phase::Merging { conflicts } => Some(format!(
                "Merging{}",
                conflicts_text(conflicts.unresolved_count())
            )),
            Phase::Rebasing {
                step,
                total,
                conflicts,
                pause,
                ..
            } => {
                let detail = if conflicts.unresolved_count() > 0 {
                    conflicts_text(conflicts.unresolved_count())
                } else if *pause == RebasePause::Edit {
                    ": paused for edit".to_owned()
                } else {
                    String::new()
                };
                Some(format!("Rebasing {step}/{total}{detail}"))
            }
            Phase::Applying {
                step,
                total,
                conflicts,
            } => Some(format!(
                "Applying patches {step}/{total}{}",
                conflicts_text(conflicts.unresolved_count())
            )),
            Phase::CherryPicking {
                conflicts,
                sequence,
            } => Some(format!(
                "Cherry-picking{}{}",
                sequence_text(*sequence),
                conflicts_text(conflicts.unresolved_count())
            )),
            Phase::Reverting {
                conflicts,
                sequence,
            } => Some(format!(
                "Reverting{}{}",
                sequence_text(*sequence),
                conflicts_text(conflicts.unresolved_count())
            )),
        };
        let lock = match disk.lock {
            LockState::HeldByOther => Some("Another git process is running".to_owned()),
            LockState::Free | LockState::HeldByUs => None,
        };
        Self {
            head,
            tracking,
            phase,
            staged: disk.status.staged().count(),
            unstaged: disk.status.unstaged().count(),
            changed_files: disk.status.entries.len(),
            lock,
            reading: false,
            stale,
        }
    }

    /// `3 staged · 5 unstaged`, or `No changes`.
    pub fn changes(&self) -> String {
        match (self.staged, self.unstaged) {
            (0, 0) => "No changes".to_owned(),
            (staged, unstaged) => format!("{staged} staged · {unstaged} unstaged"),
        }
    }

    /// Compact tracking text (`origin/main · ↑2 ↓0`, `No upstream`, or gone).
    pub fn compact_tracking(&self) -> Option<String> {
        let tracking = self.tracking.as_deref()?;
        if let Some((remote, rest)) = tracking.split_once(" · ")
            && let Some((ahead_part, behind_part)) = rest.split_once(" · ")
            && let Some(ahead) = ahead_part.strip_suffix(" to push")
            && let Some(behind) = behind_part.strip_suffix(" to pull")
        {
            return Some(format!("{remote} · ↑{ahead} ↓{behind}"));
        }
        Some(tracking.to_owned())
    }

    /// The tab badge: the number of files with any change; empty for none.
    pub fn badge(&self) -> String {
        match self.changed_files {
            0 => String::new(),
            count => count.to_string(),
        }
    }
}

#[derive(IntoElement)]
pub struct RepoSummary {
    summary: Summary,
    repository: Option<SharedString>,
    warning: Option<SharedString>,
    control: Option<gpui::AnyElement>,
    show_phase: bool,
}

impl RepoSummary {
    pub fn new(summary: Summary, _path: impl Into<SharedString>) -> Self {
        Self {
            summary,
            repository: None,
            warning: None,
            control: None,
            show_phase: true,
        }
    }

    pub fn repository(mut self, label: impl Into<SharedString>) -> Self {
        self.repository = Some(label.into());
        self
    }

    /// A control shown in the header after the branch (the Changes and
    /// History switch).
    pub fn control(mut self, control: impl IntoElement) -> Self {
        self.control = Some(control.into_any_element());
        self
    }

    /// Leaves out the line about a paused operation (the conflict screen says
    /// it better itself).
    pub fn without_phase(mut self) -> Self {
        self.show_phase = false;
        self
    }

    /// A warning shown above the changes (for example, that the file watcher
    /// could not start).
    pub fn warning(mut self, text: impl Into<SharedString>) -> Self {
        self.warning = Some(text.into());
        self
    }
}

impl RenderOnce for RepoSummary {
    fn render(self, _window: &mut Window, cx: &mut App) -> impl IntoElement {
        let p = cx.palette();
        let s = self.summary;
        let mut header = div()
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
            .border_color(hsla(p.line));
        if let Some(repository) = self.repository {
            header = header.child(
                div()
                    .max_w(px(SIDEBAR))
                    .truncate()
                    .text_style(&TEXT_BODY_MEDIUM, cx)
                    .text_color(hsla(p.ink))
                    .child(repository),
            );
        }
        if s.reading {
            header = header.child(
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_style(&TEXT_BODY, cx)
                    .text_color(hsla(p.ink_muted))
                    .child("Reading the repository…"),
            );
        } else {
            let mut ref_meta = div()
                .flex()
                .flex_wrap()
                .min_w(px(0.))
                .items_center()
                .gap(px(SPACE_2))
                .overflow_hidden()
                .child(Icon::new(IconName::Branch).small().color(p.accent))
                .child(Pill::new(s.head.clone()).max_w(SIDEBAR));
            if let Some(tracking) = &s.tracking {
                ref_meta = ref_meta.child(
                    div()
                        .min_w(px(0.))
                        .truncate()
                        .text_style(&TEXT_SMALL, cx)
                        .text_color(hsla(p.ink_muted))
                        .child(tracking.clone()),
                );
            }
            header = header.child(ref_meta);
        }

        if let Some(control) = self.control {
            header = header.child(Divider::vertical()).child(
                div()
                    .flex()
                    .flex_1()
                    .min_w(px(0.))
                    .items_center()
                    .child(control),
            );
        }

        let mut body = div().flex().flex_col().flex_none().gap(px(SPACE_2));
        let mut any = false;
        if let Some(phase) = s.phase.as_ref().filter(|_| self.show_phase) {
            body = body.child(Banner::new(BannerKind::Warning, phase.clone()));
            any = true;
        }
        if let Some(warning) = self.warning {
            body = body.child(Banner::new(BannerKind::Warning, warning));
            any = true;
        }
        // A lock held by another process is shown by the sync strip, which also
        // offers to remove a leftover one.
        if s.stale {
            body = body.child(Banner::new(
                BannerKind::Error,
                "The last read failed. What you see may be out of date.",
            ));
            any = true;
        }
        let banners = any.then(|| body.p(px(SPACE_2)).border_b_1().border_color(hsla(p.line)));
        div()
            .flex()
            .flex_col()
            .flex_none()
            .child(header)
            .children(banners)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::num::NonZeroU32;

    use invoke_core::{
        BranchName, ConflictKind, Conflicts, DiskState, Freshness, IndexId, Oid, ReadId, RefName,
        RefsSnapshot, RepoId, RepoPath, StatusSnapshot, Upstream,
    };
    use proptest::prelude::*;

    use super::*;

    fn state_with(disk: DiskState) -> RepoState {
        let mut state = RepoState::new(RepoId {
            root_commit: None,
            remote_url: None,
        });
        state.snapshot = Snapshot::Read {
            disk,
            read: ReadId(1),
        };
        state
    }

    fn disk(head: Head, phase: Phase, refs: RefsSnapshot) -> DiskState {
        DiskState {
            head,
            phase,
            index: IndexId::Absent,
            status: StatusSnapshot::default(),
            refs,
            stashes: Vec::new(),
            lock: LockState::Free,
            advanced: Default::default(),
        }
    }

    fn oid() -> Oid {
        Oid::from_hex("4f2a9c1d07b3e5a8c6f2d19e7b04a3c85d6e1f20").unwrap()
    }

    fn main_branch() -> BranchName {
        BranchName("main".to_owned())
    }

    #[test]
    fn a_new_state_is_reading() {
        let state = RepoState::new(RepoId {
            root_commit: None,
            remote_url: None,
        });
        let s = Summary::of(&state);
        assert!(s.reading);
        assert_eq!(s.changes(), "No changes");
    }

    #[test]
    fn tracking_reads_like_the_mockup() {
        let mut upstreams = BTreeMap::new();
        upstreams.insert(
            main_branch(),
            Upstream {
                name: RefName("refs/remotes/origin/main".to_owned()),
                tracking: Tracking::Apart {
                    ahead: 2,
                    behind: 0,
                },
            },
        );
        let refs = RefsSnapshot {
            refs: BTreeMap::new(),
            upstreams,
            ..RefsSnapshot::default()
        };
        let state = state_with(disk(
            Head::Branch {
                name: main_branch(),
                oid: oid(),
            },
            Phase::Clean,
            refs,
        ));
        let s = Summary::of(&state);
        assert_eq!(s.head, "main");
        assert_eq!(
            s.tracking.as_deref(),
            Some("origin/main · 2 to push · 0 to pull")
        );
        assert_eq!(s.phase, None);
    }

    #[test]
    fn detached_and_unborn_heads_are_named() {
        let detached = Summary::of(&state_with(disk(
            Head::Detached(oid()),
            Phase::Clean,
            RefsSnapshot::default(),
        )));
        assert_eq!(detached.head, "Detached HEAD at 4f2a9c1");
        assert_eq!(detached.tracking, None);
        let unborn = Summary::of(&state_with(disk(
            Head::Unborn(main_branch()),
            Phase::Clean,
            RefsSnapshot::default(),
        )));
        assert_eq!(unborn.head, "main (no commits yet)");
    }

    #[test]
    fn a_rebase_shows_its_step_and_the_conflicts_left() {
        let conflicts = Conflicts::from_parts([], []);
        let s = Summary::of(&state_with(disk(
            Head::Branch {
                name: main_branch(),
                oid: oid(),
            },
            Phase::Rebasing {
                step: 3,
                total: 7,
                conflicts,
                pause: Default::default(),
                origin: None,
            },
            RefsSnapshot::default(),
        )));
        assert_eq!(s.phase.as_deref(), Some("Rebasing 3/7"));

        let edit = Summary::of(&state_with(disk(
            Head::Branch {
                name: main_branch(),
                oid: oid(),
            },
            Phase::Rebasing {
                step: 2,
                total: 4,
                conflicts: Conflicts::from_parts([], []),
                pause: RebasePause::Edit,
                origin: None,
            },
            RefsSnapshot::default(),
        )));
        assert_eq!(edit.phase.as_deref(), Some("Rebasing 2/4: paused for edit"));
    }

    #[test]
    fn a_failed_read_marks_the_summary_stale() {
        let mut state = state_with(disk(
            Head::Unborn(main_branch()),
            Phase::Clean,
            RefsSnapshot::default(),
        ));
        state.reads.freshness = Freshness::Failed { read: ReadId(2) };
        assert!(Summary::of(&state).stale);
    }

    #[test]
    fn phase_labels_show_patch_progress_and_remaining_commands() {
        let conflicts = Conflicts::from_parts(
            [(RepoPath("file.txt".to_owned()), ConflictKind::BothModified)],
            [],
        );
        let sequence = Some(Sequence {
            remaining: NonZeroU32::new(2).unwrap(),
        });
        for (phase, expected) in [
            (Phase::Bisecting, "Bisecting"),
            (
                Phase::Applying {
                    step: 2,
                    total: 3,
                    conflicts: conflicts.clone(),
                },
                "Applying patches 2/3: 1 conflict",
            ),
            (
                Phase::CherryPicking {
                    conflicts: conflicts.clone(),
                    sequence,
                },
                "Cherry-picking (2 left): 1 conflict",
            ),
            (
                Phase::Reverting {
                    conflicts: Conflicts::default(),
                    sequence,
                },
                "Reverting (2 left)",
            ),
            (
                Phase::Reverting {
                    conflicts,
                    sequence: None,
                },
                "Reverting: 1 conflict",
            ),
        ] {
            let state = state_with(disk(
                Head::Branch {
                    name: main_branch(),
                    oid: oid(),
                },
                phase,
                RefsSnapshot::default(),
            ));
            assert_eq!(Summary::of(&state).phase.as_deref(), Some(expected));
        }
    }

    proptest! {
        /// The tracking text always carries both counts and the remote.
        #[test]
        fn tracking_text_has_both_counts(ahead in 0u32..100_000, behind in 0u32..100_000) {
            let mut upstreams = BTreeMap::new();
            upstreams.insert(main_branch(), Upstream {
                name: RefName("refs/remotes/origin/main".to_owned()),
                tracking: Tracking::Apart { ahead, behind },
            });
            let refs = RefsSnapshot { refs: BTreeMap::new(), upstreams, ..RefsSnapshot::default() };
            let state = state_with(disk(
                Head::Branch { name: main_branch(), oid: oid() },
                Phase::Clean,
                refs,
            ));
            let text = Summary::of(&state).tracking.unwrap();
            prop_assert_eq!(text, format!("origin/main · {ahead} to push · {behind} to pull"));
        }
    }
}
