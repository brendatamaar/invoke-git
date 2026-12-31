//! Targeted sequence-level conformance scenarios for F5 trace validation.
//!
//! These deterministic tests exercise model actions that random sequences in
//! `model_based.rs` hit rarely or not at all:
//! - `RemoveStaleLockRequested` / `StaleLockRemoved` (P15a, Model 1 & Model 5)
//! - double-collision whole-file retry ceiling (`!was_retry`, Model 1 & Model 5)
//! - `FetchRequested` + `PushRequested` lease rejection & acceptance (Model 2 & Model 5)
//! - killable vs non-killable cancel & queued cancel (Model 1, Model 3, Model 5)
//! - `RebaseCancelRequested` in `Editing` & `Queued`, plus edit/abort flow (Model 4)
//! - undo back to a detached `HEAD` on the same commit, and the undo below it
//!   (Model 1)
//! - real `ReadFailed` -> `RefreshRequested` recovery & `NoticeDismissed` (Model 1 & Model 5)

use std::fs;
use std::path::Path;

use harness::app::{Outcome, Outside, Window};
use harness::content::{Change, Eol};
use harness::trace::OutsideKind;
use harness::transition::{BranchSel, Pick, Target, Transition};
use harness::world::World;
use invoke_core::{
    Area, BranchName, ErrorClass, Event, FileAction, FileRequest, Notice, Oid, OpOutcome, PullMode,
    RebaseAction, RebasePlan, RebaseState, RemoteBranch, RepoPath,
};

fn whole(text: &str) -> Change {
    Change::Whole {
        lines: vec![text.into()],
        eol: Eol::Lf,
        final_newline: true,
    }
}

/// P15a stale lock removal + whole-file stage colliding twice in a row.
///
/// The first `HoldLock` triggers the single silent retry; the second `HoldLock`
/// must terminate with `ErrorClass::PreconditionChanged` (`Collision`) and must
/// NOT trigger a second retry.
#[test]
fn stale_lock_removal_and_double_collision_retry_ceiling() {
    let mut world = World::new();

    // 1. Stale lock held -> Refresh sees HeldByOther -> RemoveStaleLock -> clean.
    let lock = world.app.repo.paths.git_dir.join("index.lock");
    fs::write(&lock, b"").expect("create stale lock");
    world.app.record_outside(OutsideKind::LockAcquireForeign);
    world.app.disk_changed(&[Area::Index]);
    world.app.deliver(Event::RemoveStaleLockRequested);
    assert!(
        !lock.exists(),
        "RemoveStaleLockRequested must remove index.lock"
    );
    assert!(world.app.is_idle());

    // 2. Edit a tracked file so whole-file stage has work to do.
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("double-collision-content"),
    });

    // Arm TWO consecutive HoldLock windows:
    // - Attempt 1 hits HoldLock -> core silently retries once (`ops.retry = Some(id)`).
    // - Attempt 2 (the retry) hits HoldLock again -> core must report Collision
    //   and must NOT queue a third attempt.
    world.app.windows.push_back(Window {
        outside: Outside::HoldLock,
        before_snapshot: false,
    });
    world.app.windows.push_back(Window {
        outside: Outside::HoldLock,
        before_snapshot: false,
    });

    let based_on = world
        .app
        .state
        .fresh_disk()
        .expect("fresh disk before double-collision stage")
        .index
        .clone();
    let outcome = world.app.request(Event::FileRequested(FileRequest {
        path: RepoPath("a.txt".into()),
        action: FileAction::Stage,
        based_on,
    }));
    assert!(
        matches!(
            outcome,
            Outcome::Failed(ref f) if f.class == ErrorClass::PreconditionChanged
        ),
        "second collision must surface as PreconditionChanged, got {outcome:?}"
    );
    assert!(
        world.app.windows.is_empty(),
        "both armed windows should have been consumed (attempt 1 + single retry)"
    );
    // Now stage the whole file cleanly so `staging.rs::write_paths` exercises
    // its full `shAcquire -> shGitRun -> shVerify -> shInstall` path in traces.
    let based_on = world
        .app
        .state
        .fresh_disk()
        .expect("fresh disk before clean whole-file stage")
        .index
        .clone();
    let outcome = world.app.request(Event::FileRequested(FileRequest {
        path: RepoPath("a.txt".into()),
        action: FileAction::Stage,
        based_on,
    }));
    assert_eq!(outcome, Outcome::Succeeded);
    assert!(world.app.is_idle());
}

/// Model 2 & Model 5: remote moves, stale force-push is rejected (`PushRejected`),
/// then `FetchRequested` updates `snapTracking` and force-push succeeds.
#[test]
fn fetch_updates_lease_and_force_push_rejection_then_success() {
    let mut world = World::new();

    // Create a local commit on `main`.
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("local-commit"),
    });
    world.step(Transition::OutsideCommitAll {
        message: "local".into(),
    });

    // Move `origin/main` independently without fetching.
    world.step(Transition::OutsideRemoteMoves);

    // Force-push with stale lease must be rejected by the remote (`PushRejected`).
    let rejected = world.app.request(Event::PushRequested {
        to: RemoteBranch {
            remote: "origin".into(),
            branch: BranchName("main".into()),
        },
        force_with_lease: true,
        set_upstream: false,
    });
    assert!(
        matches!(rejected, Outcome::Failed(_)),
        "force-push with stale lease must fail, got {rejected:?}"
    );
    assert!(
        matches!(world.app.state.notice, Some(Notice::PushRejected { .. })),
        "rejected push must set Notice::PushRejected, got {:?}",
        world.app.state.notice
    );

    // Fetch refreshes tracking ref without moving local `main`.
    let fetched = world.app.request(Event::FetchRequested {
        remote: "origin".into(),
    });
    assert_eq!(fetched, Outcome::Succeeded);

    // Now force-push with the freshly fetched lease succeeds.
    let pushed = world.app.request(Event::PushRequested {
        to: RemoteBranch {
            remote: "origin".into(),
            branch: BranchName("main".into()),
        },
        force_with_lease: true,
        set_upstream: false,
    });
    assert_eq!(pushed, Outcome::Succeeded);
    world.app.deliver(Event::NoticeDismissed);
    assert!(world.app.state.notice.is_none());
}

/// Model 1, Model 3 & Model 5: killable cancel (`FetchRequested`), non-killable
/// cancel (`PullRequested`), and cancelling a queued write while `index.lock`
/// is held.
#[test]
fn cancel_killable_non_killable_and_queued_write() {
    let mut world = World::new();

    // 1. Killable op cancelled soon (`FetchRequested`).
    world.app.cancel_soon = true;
    world.app.deliver(Event::FetchRequested {
        remote: "origin".into(),
    });
    assert!(world.app.is_idle());

    // 2. Non-killable op cancelled soon (`PullRequested`).
    world.app.cancel_soon = true;
    world.app.deliver(Event::PullRequested {
        from: RemoteBranch {
            remote: "origin".into(),
            branch: BranchName("main".into()),
        },
        mode: PullMode::Merge,
    });
    assert!(world.app.is_idle());

    // 3. Queue a write while `index.lock` is held, then cancel it from the queue.
    let lock = world.app.repo.paths.git_dir.join("index.lock");
    fs::write(&lock, b"").expect("take lock");
    world.app.record_outside(OutsideKind::LockAcquireForeign);
    world.app.disk_changed(&[Area::Index]);
    world.app.deliver(Event::BranchCreateRequested {
        name: "queued-topic".into(),
        at: invoke_core::BranchStart::Head,
        switch: false,
    });
    let queued_id = world
        .app
        .state
        .ops
        .queued
        .front()
        .expect("branch create must queue while locked")
        .id;
    world.app.deliver(Event::OpCancelRequested(queued_id));
    assert!(
        world.app.state.ops.queued.is_empty(),
        "queued op must be dropped on cancel"
    );
    fs::remove_file(&lock).expect("release lock");
    world.app.record_outside(OutsideKind::LockReleaseForeign);
    world.app.disk_changed(&[Area::Index]);
    assert!(world.app.is_idle());
}

/// Model 4: `RebasePlanEdited` -> `RebaseCancelRequested` (in `Editing` and in
/// `Queued` while locked), plus interactive rebase `Edit` pause -> `Abort`.
#[test]
fn rebase_cancel_in_editing_queued_and_edit_abort_flow() {
    let editor = Path::new(env!("CARGO_BIN_EXE_harness-rebase-editor"));
    let mut world = World::with_rebase_editor(Some(editor));

    for (text, msg) in [("r1", "c1"), ("r2", "c2")] {
        world.step(Transition::WriteFile {
            file: 0,
            change: whole(text),
        });
        world.step(Transition::OutsideCommitAll {
            message: msg.into(),
        });
    }

    let listing = world
        .app
        .repo
        .git(&["rev-list", "--first-parent", "-n", "3", "HEAD"])
        .text();
    let mut ids: Vec<_> = listing.lines().rev().collect();
    let upstream = ids.remove(0);
    let plan = RebasePlan::new(
        Oid::from_hex(upstream).unwrap(),
        vec![
            (Oid::from_hex(ids[0]).unwrap(), RebaseAction::Edit),
            (Oid::from_hex(ids[1]).unwrap(), RebaseAction::Pick),
        ],
    )
    .unwrap();

    // 1. Editing -> RebaseCancelRequested -> Aborted.
    world.app.deliver(Event::RebasePlanEdited(plan.clone()));
    assert!(matches!(
        world.app.state.rebase,
        RebaseState::Editing { .. }
    ));
    world.app.deliver(Event::RebaseCancelRequested);
    assert!(matches!(world.app.state.rebase, RebaseState::Aborted));

    // 2. Queued (under held lock) -> RebaseCancelRequested -> Aborted.
    let lock = world.app.repo.paths.git_dir.join("index.lock");
    fs::write(&lock, b"").expect("take lock");
    world.app.record_outside(OutsideKind::LockAcquireForeign);
    world.app.disk_changed(&[Area::Index]);
    world.app.deliver(Event::RebasePlanEdited(plan.clone()));
    world.app.deliver(Event::RebaseStartRequested);
    assert!(matches!(world.app.state.rebase, RebaseState::Queued(_)));
    world.app.deliver(Event::RebaseCancelRequested);
    assert!(matches!(world.app.state.rebase, RebaseState::Aborted));
    fs::remove_file(&lock).expect("release lock");
    world.app.record_outside(OutsideKind::LockReleaseForeign);
    world.app.disk_changed(&[Area::Index]);

    // 3. Start rebase -> Paused(Edit) -> Abort -> Aborted.
    world.app.deliver(Event::RebasePlanEdited(plan));
    let started = world.app.request(Event::RebaseStartRequested);
    assert_eq!(started, Outcome::Succeeded);
    assert!(matches!(world.app.state.rebase, RebaseState::Paused(_)));
    let aborted = world.app.request(Event::AbortRequested);
    assert_eq!(aborted, Outcome::Succeeded);
    assert!(matches!(world.app.state.rebase, RebaseState::Aborted));
}

/// Model 1 & Model 5: real `ReadFailed` when `.git/HEAD` is corrupt, then
/// restoring `.git/HEAD` + `RefreshRequested` lands fresh and clears
/// `Notice::ReadFailed` (P20 `C1`).
#[test]
fn read_failed_sets_notice_and_fresh_read_clears_it() {
    let mut world = World::new();
    let head_path = world.app.repo.paths.git_dir.join("HEAD");
    let saved_head = fs::read(&head_path).expect("read original HEAD");

    // Corrupt HEAD so real `read_state` returns `Event::ReadFailed`.
    fs::write(&head_path, b"not-a-valid-head\n").expect("corrupt HEAD");
    world.app.record_outside(OutsideKind::OutsideOther);
    world.app.deliver(Event::RefreshRequested);
    assert!(
        matches!(world.app.state.notice, Some(Notice::ReadFailed { .. })),
        "corrupt HEAD must trigger Notice::ReadFailed, got {:?}",
        world.app.state.notice
    );

    // Refusal while Failed / not fresh, then restore HEAD and refresh.
    let refused = world.app.request(Event::CommitRequested {
        message: "".into(),
        amend: false,
    });
    assert!(
        matches!(refused, Outcome::Refused(_)),
        "empty commit message must be refused, got {refused:?}"
    );

    // Restore HEAD -> Refresh -> StateRead clears Notice::ReadFailed (P20 C1).
    fs::write(&head_path, &saved_head).expect("restore HEAD");
    world.app.record_outside(OutsideKind::OutsideOther);
    world.app.deliver(Event::RefreshRequested);
    assert!(world.app.is_idle());
    // Also exercise OpEnded(Succeeded) + NoticeDismissed.
    let ok = world.app.request(Event::BranchCreateRequested {
        name: "after-recovery".into(),
        at: invoke_core::BranchStart::Head,
        switch: false,
    });
    assert_eq!(ok, Outcome::Succeeded);
    assert!(matches!(
        world.app.state.notice,
        Some(Notice::OpEnded {
            outcome: OpOutcome::Succeeded,
            ..
        })
    ));
    world.app.deliver(Event::NoticeDismissed);
    assert!(world.app.state.notice.is_none());
}

/// The undo of a branch made at, or switched to on, the commit of a detached
/// `HEAD` checks that commit out again, detached. The stage below it is undone
/// after that. Generated sequences reach this only by chance.
#[test]
fn undo_back_to_a_detached_head_on_the_same_commit() {
    for create in [true, false] {
        let mut world = World::new();
        world.step(Transition::CreateBranch {
            name: 1,
            switch: false,
            start_back: false,
        });
        world.step(Transition::OutsideCheckout {
            target: Target::Detach,
        });
        world.step(Transition::WriteFile {
            file: 0,
            change: whole("staged below the switch"),
        });
        world.step(Transition::Stage {
            file: 0,
            pick: Pick::File,
        });
        world.step(if create {
            Transition::CreateBranch {
                name: 2,
                switch: true,
                start_back: false,
            }
        } else {
            Transition::SwitchBranch {
                name: BranchSel::Existing(0),
            }
        });
        assert_eq!(world.app.outcome(), Outcome::Succeeded, "the switch");
        for undone in ["the switch", "the stage"] {
            world.step(Transition::Undo);
            assert_eq!(world.app.outcome(), Outcome::Succeeded, "undo {undone}");
            let head = world.app.repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]);
            assert_eq!(head.text().trim(), "HEAD", "detached again");
        }
        world.check_decisions();
    }
}
