//! Backlog task 11, core half: stage and unstage go through the op queue
//! (fresh snapshot, free lock, expected index id, undo point), and the
//! status snapshot is a sorted tree-friendly list.

use invoke_core::*;
use proptest::collection::vec;
use proptest::prelude::*;

fn hex(c: char) -> Oid {
    Oid::from_hex(&c.to_string().repeat(40)).unwrap()
}

fn index(c: char) -> IndexId {
    IndexId::Checksum(hex(c))
}

fn disk(index: IndexId, lock: LockState) -> DiskState {
    DiskState {
        head: Head::Branch {
            name: BranchName("main".into()),
            oid: hex('a'),
        },
        phase: Phase::Clean,
        index,
        status: StatusSnapshot::default(),
        refs: RefsSnapshot {
            refs: [(RefName("refs/heads/main".into()), hex('a'))].into(),
            ..RefsSnapshot::default()
        },
        stashes: Vec::new(),
        lock,
        advanced: Default::default(),
    }
}

/// `index` under the `HEAD` of [`disk`].
fn expect(index: IndexId) -> Expect {
    Expect {
        head: disk(index.clone(), LockState::Free).head,
        index,
    }
}

fn request(path: &str, based_on: IndexId) -> StageRequest {
    StageRequest {
        selection: Selection::Lines {
            path: RepoPath(path.into()),
            hunk: 0,
            lines: vec![1, 2, 3],
        },
        patch: Patch("diff --git a/f b/f\n".into()),
        based_on: expect(based_on),
    }
}

/// An opened repo whose first read (`disk`) has landed.
fn ready(disk: DiskState) -> RepoState {
    let repo_id = RepoId {
        root_commit: None,
        remote_url: None,
    };
    let (state, commands) = open(repo_id);
    let Command::ReadState { read, .. } = commands[0].clone() else {
        panic!("{commands:?}");
    };
    step(state, Event::StateRead { read, disk }).0
}

#[test]
fn stage_snapshots_then_applies_with_the_expected_index() {
    let state = ready(disk(index('b'), LockState::Free));
    let (state, commands) = step(
        state,
        Event::StageRequested(request("src/a.rs", index('b'))),
    );
    let op = state.ops.running.as_ref().expect("running").id;
    assert_eq!(
        commands,
        vec![
            Command::SnapshotForUndo(UndoPoint {
                op,
                label: "Stage 3 lines in src/a.rs".into(),
                head: HeadTarget::Branch(BranchName("main".into())),
                refs: Vec::new(),
                index: index('b'),
                index_effect: IndexEffect::Rewrites,
                reverse: Reversal::Refs,
            }),
            Command::ApplyPatchToIndex {
                op,
                patch: Patch("diff --git a/f b/f\n".into()),
                expect: expect(index('b')),
            },
        ]
    );
    assert!(commands.iter().all(Command::is_write));
}

#[test]
fn unstage_labels_its_undo_point() {
    let state = ready(disk(index('b'), LockState::Free));
    let mut req = request("a.rs", index('b'));
    req.selection = Selection::Hunk {
        path: RepoPath("a.rs".into()),
        hunk: 1,
    };
    let (_, commands) = step(state, Event::UnstageRequested(req));
    let Command::SnapshotForUndo(point) = &commands[0] else {
        panic!("{commands:?}");
    };
    assert_eq!(point.label, "Unstage hunk 2 in a.rs");
}

#[test]
fn a_patch_from_an_older_index_is_refused_and_nothing_runs() {
    let state = ready(disk(index('b'), LockState::Free));
    let (state, commands) = step(state, Event::StageRequested(request("a", index('c'))));
    assert!(commands.is_empty(), "{commands:?}");
    assert!(state.ops.running.is_none() && state.ops.queued.is_empty());
    assert_eq!(
        state.notice,
        Some(Notice::Refused {
            action: Action::Stage,
            reason: Refusal::StaleDiff
        })
    );
}

/// The ways `HEAD` can differ from [`disk`]'s while the index does not.
fn moved_heads() -> Vec<Head> {
    let (main, other) = (BranchName("main".into()), BranchName("other".into()));
    vec![
        // A commit elsewhere.
        Head::Branch {
            name: main.clone(),
            oid: hex('f'),
        },
        // A switch to another branch on the same commit.
        Head::Branch {
            name: other,
            oid: hex('a'),
        },
        // The same commit, detached.
        Head::Detached(hex('a')),
        Head::Unborn(main),
    ]
}

/// A disk with the index `b` and another `HEAD` than [`disk`]'s.
fn head_moved(head: Head) -> DiskState {
    DiskState {
        head,
        ..disk(index('b'), LockState::Free)
    }
}

/// A commit elsewhere can leave the index file as it was: a part staged or
/// unstaged from the diff before it is refused all the same, and one from
/// the diff read again runs.
#[test]
fn a_patch_from_an_older_head_is_refused_until_the_diff_is_read_again() {
    for head in moved_heads() {
        for (action, event) in [
            (
                Action::Stage,
                Event::StageRequested as fn(StageRequest) -> Event,
            ),
            (Action::Unstage, Event::UnstageRequested),
        ] {
            let state = ready(head_moved(head.clone()));
            let mut stale = request("a", index('b'));
            assert!(!state.patch_is_current(&stale.based_on), "{head:?}");
            let (state, commands) = step(state, event(stale.clone()));
            assert!(commands.is_empty(), "{head:?}: {commands:?}");
            assert!(state.ops.running.is_none() && state.ops.queued.is_empty());
            let reason = Refusal::StaleDiff;
            assert_eq!(state.notice, Some(Notice::Refused { action, reason }));

            stale.based_on.head = head.clone();
            assert!(state.patch_is_current(&stale.based_on), "{head:?}");
            let (_, commands) = step(state, event(stale.clone()));
            assert!(
                commands.iter().any(|command| matches!(
                    command,
                    Command::ApplyPatchToIndex { expect, .. } if *expect == stale.based_on
                )),
                "{head:?}: {commands:?}"
            );
        }
    }
}

/// `HEAD` moves while the request waits in the queue.
#[test]
fn a_queued_stage_checks_the_head_it_will_really_run_on() {
    for head in moved_heads() {
        let state = ready(disk(index('b'), LockState::HeldByOther));
        let (state, _) = step(state, Event::StageRequested(request("a", index('b'))));
        assert_eq!(state.ops.queued.len(), 1);
        let (state, commands) = step(state, Event::RefreshRequested);
        let read = read_asked(&commands).expect("a read");
        let disk = head_moved(head);
        let (state, commands) = step(state, Event::StateRead { read, disk });
        assert!(commands.is_empty(), "{commands:?}");
        assert_eq!(
            state.notice,
            Some(Notice::Refused {
                action: Action::Stage,
                reason: Refusal::StaleDiff
            })
        );
    }
}

/// A discard's diff is index to worktree: `HEAD` is no side of it, so a
/// `HEAD` that moved neither makes that diff old nor refuses the discard.
#[test]
fn a_discard_does_not_depend_on_head() {
    for head in moved_heads() {
        let state = ready(head_moved(head));
        assert!(state.diff_is_current(&index('b')));
        let StageRequest {
            selection, patch, ..
        } = request("a", index('b'));
        let (_, commands) = step(
            state,
            Event::DiscardRequested(DiscardRequest {
                selection,
                patch,
                based_on: index('b'),
                expect_file: Some(hex('e')),
            }),
        );
        assert!(
            matches!(
                commands.as_slice(),
                [
                    Command::SnapshotForUndo(_),
                    Command::ApplyPatchToWorktree { .. }
                ]
            ),
            "{commands:?}"
        );
    }
}

#[test]
fn an_empty_patch_is_refused_at_once() {
    let state = ready(disk(index('b'), LockState::Free));
    let mut req = request("a", index('b'));
    req.patch = Patch(String::new());
    let (state, commands) = step(state, Event::UnstageRequested(req));
    assert!(commands.is_empty());
    assert!(state.ops.queued.is_empty() && state.ops.running.is_none());
    assert_eq!(
        state.notice,
        Some(Notice::Refused {
            action: Action::Unstage,
            reason: Refusal::NothingSelected
        })
    );
}

#[test]
fn stage_waits_for_the_lock_then_runs_on_the_fresh_read() {
    let state = ready(disk(index('b'), LockState::HeldByOther));
    let (state, commands) = step(state, Event::StageRequested(request("a", index('b'))));
    assert!(commands.is_empty());
    assert_eq!(state.ops.queued.len(), 1);
    let (state, commands) = step(state, Event::RefreshRequested);
    let [Command::ReadState { read, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    let (_, commands) = step(
        state,
        Event::StateRead {
            read: *read,
            disk: disk(index('b'), LockState::Free),
        },
    );
    assert!(matches!(
        commands.as_slice(),
        [
            Command::SnapshotForUndo(_),
            Command::ApplyPatchToIndex { .. }
        ]
    ));
}

#[test]
fn a_queued_stage_checks_the_index_it_will_really_run_on() {
    // The index moves while the stage waits: the fresh read has another id.
    let state = ready(disk(index('b'), LockState::HeldByOther));
    let (state, _) = step(state, Event::StageRequested(request("a", index('b'))));
    let (state, commands) = step(state, Event::RefreshRequested);
    let [Command::ReadState { read, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    let (state, commands) = step(
        state,
        Event::StateRead {
            read: *read,
            disk: disk(index('c'), LockState::Free),
        },
    );
    assert!(commands.is_empty());
    assert!(state.ops.queued.is_empty() && state.ops.running.is_none());
    assert_eq!(
        state.notice,
        Some(Notice::Refused {
            action: Action::Stage,
            reason: Refusal::StaleDiff
        })
    );
}

#[test]
fn a_finished_stage_can_be_undone() {
    let state = ready(disk(index('b'), LockState::Free));
    let (state, _) = step(state, Event::StageRequested(request("a.rs", index('b'))));
    let op = state.ops.running.as_ref().unwrap().id;
    let (state, _) = step(state, Event::UndoSnapshotTaken { op, tree: hex('c') });
    let (state, commands) = step(state, Event::OpFinished(op, OpOutcome::Succeeded));
    let [Command::ReadState { read, .. }] = commands.as_slice() else {
        panic!("{commands:?}");
    };
    // The write changed the index id; refs and head stay.
    let (state, _) = step(
        state,
        Event::StateRead {
            read: *read,
            disk: disk(index('d'), LockState::Free),
        },
    );
    let entry = state.undo.entries.back().expect("an undo point");
    assert_eq!(entry.point.label, "Stage 3 lines in a.rs");
    assert_eq!(entry.after_index, index('d'));
    let (_, commands) = step(state, Event::UndoRequested);
    assert!(
        matches!(commands.as_slice(), [Command::ReplayUndo(replay)] if replay.tree == hex('c')),
        "{commands:?}"
    );
}

#[test]
fn a_failed_stage_leaves_no_undo_point() {
    let state = ready(disk(index('b'), LockState::Free));
    let (state, _) = step(state, Event::StageRequested(request("a.rs", index('b'))));
    let op = state.ops.running.as_ref().unwrap().id;
    let (state, _) = step(state, Event::UndoSnapshotTaken { op, tree: hex('c') });
    let failure = Failure {
        class: ErrorClass::PreconditionChanged,
        details: "index changed".into(),
    };
    let (state, commands) = step(state, Event::OpFinished(op, OpOutcome::Failed(failure)));
    assert!(
        commands.contains(&Command::PruneUndo(vec![op])),
        "{commands:?}"
    );
    assert!(state.undo.entries.is_empty());
}

proptest! {
    #[test]
    fn whole_file_stage_and_unstage_are_guarded_and_snapshot_the_raw_index(
        path in "[a-z]{1,12}",
        current in any::<bool>(),
        unstage in any::<bool>(),
    ) {
        let based_on = index('b');
        let state = ready(disk(if current { based_on.clone() } else { index('c') }, LockState::Free));
        let path = RepoPath(path);
        let action = if unstage { FileAction::Unstage } else { FileAction::Stage };
        let (_, commands) = step(state, Event::FileRequested(FileRequest {
            action, path: path.clone(), based_on: based_on.clone(),
        }));
        if current {
            let args = if unstage {
                GitArgs::RestoreStagedPaths(vec![path])
            } else {
                GitArgs::AddPaths(vec![path])
            };
            let correct = matches!(commands.as_slice(),
                [Command::SnapshotForUndo(point), Command::RunGit { args: actual, expect, .. }]
                    if point.index == based_on && point.index_effect == IndexEffect::RestoreBytes
                        && *actual == args && expect.index == based_on);
            prop_assert!(correct, "{commands:?}");
        } else {
            prop_assert!(commands.is_empty());
        }
    }

    /// Whatever the disk looks like, a stage runs exactly when its diff
    /// was made against the index on disk, and then expects that index.
    #[test]
    fn a_stage_runs_iff_its_diff_matches_the_index(
        disk_index in prop_oneof![Just(IndexId::Absent), "[a-f]".prop_map(|c| index(c.chars().next().unwrap()))],
        based_on in prop_oneof![Just(IndexId::Absent), "[a-f]".prop_map(|c| index(c.chars().next().unwrap()))],
        unstage in any::<bool>(),
    ) {
        let state = ready(disk(disk_index.clone(), LockState::Free));
        let req = request("a", based_on.clone());
        let event = if unstage { Event::UnstageRequested(req) } else { Event::StageRequested(req) };
        let (state, commands) = step(state, event);
        if based_on == disk_index {
            let applied = commands.iter().any(|c| matches!(
                c,
                Command::ApplyPatchToIndex { expect, .. } if expect.index == disk_index
            ));
            prop_assert!(applied, "{:?}", commands);
        } else {
            prop_assert!(commands.is_empty());
            prop_assert_eq!(
                state.notice,
                Some(Notice::Refused {
                    action: if unstage { Action::Unstage } else { Action::Stage },
                    reason: Refusal::StaleDiff,
                })
            );
        }
    }

    /// The status list is sorted by path, has one entry per path, keeps
    /// every change, and each directory is one contiguous run.
    #[test]
    fn status_snapshots_are_sorted_merged_and_tree_ordered(
        raw in vec(
            (
                "[a-c.\\-]{1,2}(/[a-c.\\-]{1,2}){0,2}",
                proptest::option::of(Just(FileChange::Modified)),
                proptest::option::of(Just(FileChange::Untracked)),
            ),
            0..12,
        )
    ) {
        let entries: Vec<StatusEntry> = raw
            .iter()
            .map(|(path, staged, unstaged)| StatusEntry {
                path: RepoPath(path.clone()),
                staged: staged.clone(),
                unstaged: unstaged.clone(),
            })
            .collect();
        let snapshot = StatusSnapshot::from_entries(entries);
        let paths: Vec<&str> = snapshot.entries.iter().map(|e| e.path.0.as_str()).collect();
        prop_assert!(paths.windows(2).all(|w| w[0] < w[1]), "{:?}", paths);
        for entry in &snapshot.entries {
            prop_assert!(entry.staged.is_some() || entry.unstaged.is_some());
        }
        for (path, _, _) in &raw {
            let staged_any = raw.iter().any(|(p, s, _)| p == path && s.is_some());
            let unstaged_any = raw.iter().any(|(p, _, u)| p == path && u.is_some());
            let found = snapshot.entries.iter().find(|e| e.path.0 == *path);
            prop_assert_eq!(found.is_some(), staged_any || unstaged_any);
            if let Some(found) = found {
                prop_assert_eq!(found.staged.is_some(), staged_any);
                prop_assert_eq!(found.unstaged.is_some(), unstaged_any);
            }
        }
        // Every directory prefix is contiguous.
        let mut closed: Vec<String> = Vec::new();
        let mut open_dirs: Vec<String> = Vec::new();
        for path in &paths {
            let mut dirs: Vec<String> = Vec::new();
            let mut at = 0;
            while let Some(slash) = path[at..].find('/') {
                at += slash + 1;
                dirs.push(path[..at].to_owned());
            }
            for gone in open_dirs.iter().filter(|d| !dirs.contains(d)).cloned().collect::<Vec<_>>() {
                closed.push(gone);
            }
            open_dirs = dirs;
            for dir in &open_dirs {
                prop_assert!(!closed.contains(dir), "{} reopened in {:?}", dir, paths);
            }
        }
    }
}

// P12: whole-file staging that collides with another git process (an
// editor refreshing the index) runs once more on the next fresh read.

/// The read the last step asked for, delivered with `index` on disk.
fn land_read(state: RepoState, commands: &[Command], index: IndexId) -> (RepoState, Vec<Command>) {
    let read = commands
        .iter()
        .rev()
        .find_map(|command| match command {
            Command::ReadState { read, .. } => Some(*read),
            _ => None,
        })
        .expect("a read was asked for");
    step(
        state,
        Event::StateRead {
            read,
            disk: disk(index, LockState::Free),
        },
    )
}

fn failed(class: ErrorClass) -> OpOutcome {
    OpOutcome::Failed(Failure {
        class,
        details: "index changed".into(),
    })
}

fn file_request(action: FileAction, based_on: IndexId) -> Event {
    Event::FileRequested(FileRequest {
        path: RepoPath("a.rs".into()),
        action,
        based_on,
    })
}

fn runs_git(commands: &[Command]) -> Option<OpId> {
    commands.iter().find_map(|command| match command {
        Command::RunGit { op, .. } => Some(*op),
        _ => None,
    })
}

#[test]
fn a_whole_file_stage_that_collides_runs_once_more_without_a_notice() {
    let state = ready(disk(index('b'), LockState::Free));
    let (state, commands) = step(state, file_request(FileAction::Stage, index('b')));
    let first = runs_git(&commands).expect("runs");
    let (state, commands) = step(
        state,
        Event::OpFinished(first, failed(ErrorClass::PreconditionChanged)),
    );
    assert_eq!(state.notice, None, "a collision is not reported yet");
    assert!(state.ops.running.is_none());
    let retry = state.ops.retry.expect("queued again");
    // The editor's refresh moved the index: the retry still runs on it.
    let (state, commands) = land_read(state, &commands, index('c'));
    assert_eq!(runs_git(&commands), Some(retry));
    let (state, _) = step(
        state,
        Event::OpFinished(retry, failed(ErrorClass::PreconditionChanged)),
    );
    // Only once: the second collision is the user's to see.
    assert!(matches!(
        state.notice,
        Some(Notice::OpEnded { op, outcome: OpOutcome::Failed(_) }) if op == retry
    ));
    assert!(state.ops.queued.is_empty() && state.ops.retry.is_none());
}

#[test]
fn patches_and_other_failures_are_not_run_again() {
    // A hunk patch was built from one index: it is never retried.
    let state = ready(disk(index('b'), LockState::Free));
    let (state, _) = step(state, Event::StageRequested(request("a", index('b'))));
    let op = state.ops.running.as_ref().unwrap().id;
    let (state, _) = step(
        state,
        Event::OpFinished(op, failed(ErrorClass::PreconditionChanged)),
    );
    assert!(state.ops.queued.is_empty() && state.ops.retry.is_none());
    assert!(state.notice.is_some());

    // Another kind of failure is reported at once.
    let state = ready(disk(index('b'), LockState::Free));
    let (state, commands) = step(state, file_request(FileAction::Unstage, index('b')));
    let op = runs_git(&commands).unwrap();
    let (state, _) = step(state, Event::OpFinished(op, failed(ErrorClass::Bug)));
    assert!(state.ops.queued.is_empty() && state.ops.retry.is_none());
    assert!(state.notice.is_some());
}

fn error_class() -> impl Strategy<Value = ErrorClass> {
    prop_oneof![
        Just(ErrorClass::Expected),
        Just(ErrorClass::PreconditionChanged),
        Just(ErrorClass::Environment),
        Just(ErrorClass::Bug),
    ]
}

proptest! {
    // However often a whole-file stage or unstage collides, git runs it at
    // most twice, and every failure is reported except one first collision.
    #[test]
    fn a_collision_is_retried_at_most_once(
        stage: bool,
        classes in vec(error_class(), 1..5),
        moved in vec(any::<bool>(), 5),
    ) {
        let action = if stage { FileAction::Stage } else { FileAction::Unstage };
        let state = ready(disk(index('b'), LockState::Free));
        let (mut state, mut commands) = step(state, file_request(action, index('b')));
        let mut runs = 0;
        for (at, class) in classes.iter().enumerate() {
            let Some(op) = runs_git(&commands) else { break };
            runs += 1;
            let first = runs == 1;
            let collided = *class == ErrorClass::PreconditionChanged;
            let (next, asked) = step(state, Event::OpFinished(op, failed(*class)));
            prop_assert_eq!(next.notice.is_none(), first && collided);
            prop_assert_eq!(next.ops.retry.is_some(), first && collided);
            let on_disk = if moved[at] { index('c') } else { index('b') };
            (state, commands) = land_read(next, &asked, on_disk);
        }
        prop_assert!(runs <= 2, "ran {} times", runs);
        prop_assert!(state.ops.queued.is_empty());
    }
}

// Several whole files at once: one undo point, one git run.

fn files_request(paths: &[&str], action: IndexAction, based_on: IndexId) -> Event {
    Event::FilesRequested(FilesRequest {
        paths: paths.iter().map(|path| RepoPath((*path).into())).collect(),
        action,
        based_on,
    })
}

#[test]
fn an_empty_file_list_is_refused_at_once() {
    let state = ready(disk(index('b'), LockState::Free));
    let (state, commands) = step(state, files_request(&[], IndexAction::Unstage, index('b')));
    assert!(commands.is_empty(), "{commands:?}");
    assert_eq!(
        state.notice,
        Some(Notice::Refused {
            action: Action::Unstage,
            reason: Refusal::NothingSelected,
        })
    );
}

proptest! {
    // A list of files runs as one guarded write, with one undo point that
    // restores the whole index, exactly when its index is the one on disk;
    // a collision is retried like a single file.
    #[test]
    fn several_files_run_as_one_write(
        names in proptest::collection::btree_set("[a-z]{1,6}(/[a-z]{1,6})?", 1..8),
        unstage: bool,
        current: bool,
    ) {
        let names: Vec<&str> = names.iter().map(String::as_str).collect();
        let action = if unstage { IndexAction::Unstage } else { IndexAction::Stage };
        let on_disk = if current { index('b') } else { index('c') };
        let state = ready(disk(on_disk, LockState::Free));
        let (state, commands) = step(state, files_request(&names, action, index('b')));
        if !current {
            prop_assert!(commands.is_empty());
            let refused = matches!(state.notice, Some(Notice::Refused { reason: Refusal::StaleDiff, .. }));
            prop_assert!(refused);
            return Ok(());
        }
        let paths: Vec<RepoPath> = names.iter().map(|name| RepoPath((*name).into())).collect();
        let args = if unstage {
            GitArgs::RestoreStagedPaths(paths.clone())
        } else {
            GitArgs::AddPaths(paths.clone())
        };
        let [Command::SnapshotForUndo(point), Command::RunGit { op, args: actual, .. }] =
            commands.as_slice()
        else {
            return Err(TestCaseError::fail(format!("{commands:?}")));
        };
        prop_assert_eq!(actual, &args);
        prop_assert_eq!(point.index_effect, IndexEffect::RestoreBytes);
        let verb = if unstage { "Unstage" } else { "Stage" };
        let label = if names.len() == 1 {
            format!("{verb} {}", names[0])
        } else {
            format!("{verb} {} files", names.len())
        };
        prop_assert_eq!(&point.label, &label);
        // A collision runs the same list once more.
        let (state, asked) = step(state.clone(), Event::OpFinished(*op, failed(ErrorClass::PreconditionChanged)));
        prop_assert!(state.notice.is_none() && state.ops.retry.is_some());
        let (_, commands) = land_read(state, &asked, index('c'));
        let rerun = commands.iter().any(|command| matches!(command, Command::RunGit { args: again, .. } if *again == args));
        prop_assert!(rerun, "{commands:?}");
    }
}

/// A disk whose index is `index` and which has something staged, so a
/// commit is planned.
fn staged_disk(index: IndexId) -> DiskState {
    let mut disk = disk(index, LockState::Free);
    disk.status = StatusSnapshot::from_entries([StatusEntry {
        path: RepoPath("a".into()),
        staged: Some(FileChange::Modified),
        unstaged: Some(FileChange::Modified),
    }]);
    disk
}

/// The read a step asked for, if any.
fn read_asked(commands: &[Command]) -> Option<ReadId> {
    commands.iter().rev().find_map(|command| match command {
        Command::ReadState { read, .. } => Some(*read),
        _ => None,
    })
}

/// F1 `A4` (R1, R1b): a diff on screen stops being current as soon as one
/// of our own writes is running or waiting, and stays so until the read
/// after it lands; then only a diff of the new index is current.
#[test]
fn a_diff_is_current_only_when_settled_on_its_own_index() {
    let state = ready(staged_disk(index('b')));
    assert!(state.diff_is_current(&index('b')));
    assert!(!state.diff_is_current(&index('c')));

    // R1b: the first hunk of a diff is staged; the second click on the
    // same diff must wait.
    let (state, _) = step(state, Event::StageRequested(request("a", index('b'))));
    let op = state.ops.running.as_ref().expect("running").id;
    assert!(!state.diff_is_current(&index('b')));
    let (state, commands) = step(state, Event::OpFinished(op, OpOutcome::Succeeded));
    assert!(!state.diff_is_current(&index('b')), "read still pending");
    let read = read_asked(&commands).expect("a read after the write");
    let (state, _) = step(
        state,
        Event::StateRead {
            read,
            disk: staged_disk(index('c')),
        },
    );
    assert!(
        !state.diff_is_current(&index('b')),
        "our own write moved it"
    );
    assert!(state.diff_is_current(&index('c')));

    // R1: while our commit runs, no diff is current.
    let (state, _) = step(
        state,
        Event::CommitRequested {
            message: "m".into(),
            amend: false,
        },
    );
    assert!(state.ops.running.is_some());
    assert!(!state.diff_is_current(&index('c')));
}

/// Our own work (a long fetch, a request in the queue) does not make the
/// diff old, so the app must not say so; a repo that moved, or a read that is
/// still to land, does while nothing of ours runs.
#[test]
fn only_an_idle_app_calls_a_diff_older() {
    let based_on = expect(index('b'));
    let basis = |state: &RepoState| state.patch_basis(Some(&based_on));

    let idle = ready(disk(index('b'), LockState::Free));
    assert_eq!(basis(&idle), PatchBasis::Current);
    assert_eq!(idle.patch_basis(None), PatchBasis::Older, "no diff loaded");

    let (fetching, _) = step(
        idle.clone(),
        Event::FetchRequested {
            remote: "origin".into(),
        },
    );
    assert!(fetching.ops.running.is_some());
    assert_eq!(basis(&fetching), PatchBasis::Busy);
    assert_eq!(fetching.patch_basis(None), PatchBasis::Busy);

    let locked = ready(disk(index('b'), LockState::HeldByOther));
    assert_eq!(basis(&locked), PatchBasis::Current);
    let (queued, _) = step(locked, Event::StageRequested(request("a", index('b'))));
    assert!(queued.ops.running.is_none() && queued.ops.queued.len() == 1);
    assert_eq!(basis(&queued), PatchBasis::Busy);

    for head in moved_heads() {
        assert_eq!(basis(&ready(head_moved(head))), PatchBasis::Older);
    }
    let index_moved = ready(disk(index('c'), LockState::Free));
    assert_eq!(basis(&index_moved), PatchBasis::Older);

    let (reading, commands) = step(idle, Event::RefreshRequested);
    assert_eq!(basis(&reading), PatchBasis::Older, "read still to land");
    let read = read_asked(&commands).expect("a read");
    let disk = disk(index('b'), LockState::Free);
    let (read_back, _) = step(reading, Event::StateRead { read, disk });
    assert_eq!(basis(&read_back), PatchBasis::Current);
}

/// What the user does, one step at a time, with no outside process.
#[derive(Clone, Debug)]
enum UserStep {
    /// Click a hunk of the diff on screen.
    Hunk,
    Commit,
    /// The running write of ours ends.
    Finish,
    /// The read the core asked for lands; our writes changed the index.
    Land,
    /// The diff on screen is read again from the newest snapshot.
    Reload,
}

fn user_step() -> impl Strategy<Value = UserStep> {
    prop_oneof![
        3 => Just(UserStep::Hunk),
        1 => Just(UserStep::Commit),
        2 => Just(UserStep::Finish),
        2 => Just(UserStep::Land),
        2 => Just(UserStep::Reload),
    ]
}

proptest! {
    /// F1 `A4`, `progressIfQuiet`: when hunk clicks wait for
    /// `patch_is_current`, as the app does, our own writes never make a
    /// hunk stage fail as stale, and every click that is let through runs.
    #[test]
    fn gated_hunk_clicks_are_never_refused_as_stale(
        steps in vec(user_step(), 1..40)
    ) {
        let mut state = ready(staged_disk(index('0')));
        let mut on_screen = index('0');
        let mut next = 1u8;
        let mut read = None;
        for user in steps {
            let event = match user {
                UserStep::Hunk if state.patch_is_current(&expect(on_screen.clone())) => {
                    Event::StageRequested(request("a", on_screen.clone()))
                }
                UserStep::Hunk => continue,
                UserStep::Commit => Event::CommitRequested {
                    message: "m".into(),
                    amend: false,
                },
                UserStep::Finish => match &state.ops.running {
                    Some(running) => Event::OpFinished(running.id, OpOutcome::Succeeded),
                    None => continue,
                },
                UserStep::Land => match read.take() {
                    Some(read) => {
                        // Each write of ours gives the index a new id.
                        let id = char::from_digit(u32::from(next % 16), 16).unwrap();
                        next += 1;
                        Event::StateRead { read, disk: staged_disk(index(id)) }
                    }
                    None => continue,
                },
                UserStep::Reload => {
                    if let Some(disk) = state.fresh_disk() {
                        on_screen = disk.index.clone();
                    }
                    continue;
                }
            };
            let (after, commands) = step(state, event);
            state = after;
            if let Some(asked) = read_asked(&commands) {
                read = Some(asked);
            }
            prop_assert!(
                !matches!(
                    state.notice,
                    Some(Notice::Refused { reason: Refusal::StaleDiff, .. })
                ),
                "{:?}",
                state.notice
            );
        }
    }
}
