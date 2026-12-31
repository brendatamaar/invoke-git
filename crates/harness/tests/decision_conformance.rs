//! Sequence-level decision conformance (F4) for Law 15: partial staging
//! changes only the selected lines.
//!
//! Each case is a short sequence of edits, hunk and line stages and
//! unstages on the real core and shell; every partial stage or unstage the
//! app applied is recorded in the F3 diff `Case7` layout (kind 15) and the
//! whole sequence goes to `specs/bend/decisions/RUN.bend` once, where
//! `specs/bend/diff/REF.bend` `expected` judges it. The twin compares the
//! repos after every step, as in `model_based.rs`.
//!
//! `INVOKE_BEND` (`required` | unset | `off`) and `INVOKE_BEND_TIMEOUT` as
//! in F3; `INVOKE_HARNESS_CASES` sets the number of sequences (default 32
//! here). On Windows and macOS the decision check is skipped with a message.

use harness::content::change;
use harness::transition::{Pick, Transition};
use harness::world::World;
use proptest::prelude::*;
use proptest::test_runner::Config;

fn pick() -> impl Strategy<Value = Pick> {
    prop_oneof![
        1 => (0..8usize).prop_map(Pick::Hunk),
        2 => (0..8usize, any::<u32>()).prop_map(|(hunk, mask)| Pick::Lines { hunk, mask }),
    ]
}

fn step() -> impl Strategy<Value = Transition> {
    let file = 0..3usize;
    prop_oneof![
        3 => (file.clone(), change()).prop_map(|(file, change)| Transition::WriteFile { file, change }),
        4 => (file.clone(), pick()).prop_map(|(file, pick)| Transition::Stage { file, pick }),
        2 => (file, pick()).prop_map(|(file, pick)| Transition::Unstage { file, pick }),
    ]
}

fn cases() -> u32 {
    std::env::var("INVOKE_HARNESS_CASES")
        .ok()
        .and_then(|value| value.trim().parse().ok())
        .unwrap_or(32)
}

proptest! {
    #![proptest_config(Config {
        cases: cases(),
        failure_persistence: None,
        max_shrink_iters: 200,
        ..Config::default()
    })]

    /// Law 15 (owner): every partial stage or unstage the app applied in a
    /// sequence matches the Bend diff reference for the repo's own texts.
    #[test]
    fn law_15_partial_staging_changes_only_selected_lines(
        steps in prop::collection::vec(step(), 1..14),
        skip_hash in prop::bool::weighted(0.25),
    ) {
        let mut world = World::with_options(None, skip_hash);
        for transition in steps {
            world.step(transition);
        }
        world.check_decisions();
    }
}

/// The sequences do reach the law: a hunk stage after an edit records one
/// kind-15 case (so the owner above never passes on zero cases).
#[test]
fn law_15_cases_are_recorded() {
    use harness::content::{Change, Eol};
    let mut world = World::new();
    world.step(Transition::WriteFile {
        file: 0,
        change: Change::Whole {
            lines: vec!["one".into(), "two".into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    });
    world.step(Transition::Stage {
        file: 0,
        pick: Pick::Lines { hunk: 0, mask: 1 },
    });
    let l15 = world
        .app
        .recorder
        .cases
        .iter()
        .filter(|case| case.ns.first() == Some(&15))
        .count();
    assert_eq!(l15, 1, "one partial stage, one law 15 case");
}

/// The check can fail: Bend answers `fail` for a known-bad law 15 case.
#[test]
fn law_15_canary_is_refused() {
    if !cfg!(target_os = "linux") || harness::bend::bend_available().is_none() {
        return;
    }
    let run = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/bend/decisions/RUN.bend");
    let input = harness::record::frame(harness::record::MODE_DECISIONS, &[harness::l15::canary()]);
    let verdicts = harness::bend::run(&run, &input, 1);
    assert!(
        matches!(verdicts[0], harness::bend::Verdict::Fail(_)),
        "the law 15 canary got {:?}, not fail",
        verdicts[0]
    );
}

// ---- Deterministic decision scenarios (F4: R01–R06, R10) --------------------

/// R01a & R01b on a ref-only write (`CreateBranch { switch: false }`), where
/// plain git neither locks `.git/index.lock` nor reads the index, so only the
/// shell's guard refuses.
#[test]
fn r01_ref_only_write_refuses_lock_and_index_change_in_window() {
    use harness::app::Outside;
    let mut world = World::new();
    for outside in [Outside::HoldLock, Outside::RestageSameSize] {
        world.step(Transition::InWindow {
            write: Box::new(Transition::CreateBranch {
                name: 1,
                switch: false,
                start_back: false,
            }),
            outside,
            before_snapshot: false,
        });
    }
    world.check_decisions();
}

/// R03a & R03b: (a) undo of a discard refuses when the file was edited
/// afterwards (`R03b:discard`); (b) undo refuses when the index changed even
/// after an outside git command where the old hand-written model was ambiguous
/// (`R03a:index`).
#[test]
fn r03_undo_refuses_edited_discard_and_outside_index_change() {
    use harness::content::{Change, Eol};
    let whole = |text: &str| Change::Whole {
        lines: vec![text.into()],
        eol: Eol::Lf,
        final_newline: true,
    };
    let mut world = World::new();
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("edited"),
    });
    world.step(Transition::DiscardThenUndo {
        file: 0,
        pick: Pick::File,
        edit: Some(whole("edited after discard")),
    });
    // Now commit, let an outside command refresh the index bytes, then undo.
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("for commit"),
    });
    world.step(Transition::Stage {
        file: 0,
        pick: Pick::File,
    });
    world.step(Transition::Commit {
        message: "c".into(),
        amend: false,
    });
    world.step(Transition::OutsideRefresh);
    world.step(Transition::Undo);
    world.check_decisions();
}

/// R06b: cherry-pick conflict leaves `HEAD` on its branch while paused, so
/// `request_push` enqueues and `dispatch_push` must refuse `RepoBusy`.
/// Resolving the file first (before continuing) leaves the index clean while
/// still in `Phase::CherryPicking`, so a buggy `dispatch_push` actually runs
/// and reaches Bend (`decision R06b`) instead of failing in `write-tree`.
#[test]
fn r06b_force_push_refused_while_cherry_pick_paused() {
    use harness::content::{Change, Eol};
    use invoke_core::{Area, BranchName, Event, Oid, RemoteBranch, RepoPath, ResolveChoice};
    let whole = |text: &str| Change::Whole {
        lines: vec![text.into()],
        eol: Eol::Lf,
        final_newline: true,
    };
    let mut world = World::new();
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("main side"),
    });
    world.step(Transition::OutsideCommitAll {
        message: "main".into(),
    });
    world.step(Transition::CreateBranch {
        name: 1,
        switch: true,
        start_back: true,
    });
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("feat side"),
    });
    world.step(Transition::OutsideCommitAll {
        message: "feat".into(),
    });
    let main = world.app.repo.git(&["rev-parse", "main"]).text();
    world
        .app
        .deliver(Event::CherryPickRequested(Oid::from_hex(&main).unwrap()));
    // Resolve the conflict without continuing: still paused (`CHERRY_PICK_HEAD`),
    // `HEAD` on branch, clean index.
    world.app.repo.write("a.txt", "resolved\n");
    world.app.disk_changed(&[Area::Worktree]);
    world.app.deliver(Event::ResolveFileRequested {
        path: RepoPath("a.txt".into()),
        choice: ResolveChoice::Manual,
    });
    // Force push must be enqueued by R06a and refused RepoBusy by R06b.
    world.app.deliver(Event::PushRequested {
        to: RemoteBranch {
            remote: "origin".into(),
            branch: BranchName("main".into()),
        },
        force_with_lease: true,
        set_upstream: false,
    });
    world.check_decisions();
}

/// R10: cancelling a running `Pull` never emits `CancelOp` (`may_kill = false`).
#[test]
fn r10_pull_is_never_killed_on_cancel() {
    use invoke_core::{BranchName, Event, PullMode, RemoteBranch};
    let mut world = World::new();
    world.app.cancel_soon = true;
    world.app.deliver(Event::PullRequested {
        from: RemoteBranch {
            remote: "origin".into(),
            branch: BranchName("main".into()),
        },
        mode: PullMode::Merge,
    });
    let r10 = world
        .app
        .recorder
        .cases
        .iter()
        .filter(|c| c.ns.first() == Some(&12))
        .count();
    assert!(r10 >= 1, "expected an R10 case for Pull");
    world.check_decisions();
}

/// R04a & R04b: cancelling a commit during a slow `post-commit` hook (after
/// `HEAD` already moved) must report `Succeeded` and keep the undo point.
#[cfg(unix)]
#[test]
fn r04_cancel_after_commit_lands_reports_succeeded_and_keeps_undo() {
    use harness::content::{Change, Eol};
    use invoke_core::Event;
    use std::os::unix::fs::PermissionsExt;

    let mut world = World::new();
    let marker = world.app.repo.paths.git_dir.join("in-post-commit");
    let hook = world.app.repo.paths.git_dir.join("hooks/post-commit");
    std::fs::create_dir_all(hook.parent().unwrap()).unwrap();
    std::fs::write(
        &hook,
        format!(
            "#!/bin/sh\ntouch {}\nsleep 2\n",
            harness::gitdir::quote(&marker.display().to_string())
        ),
    )
    .unwrap();
    std::fs::set_permissions(&hook, std::fs::Permissions::from_mode(0o755)).unwrap();

    world.step(Transition::WriteFile {
        file: 0,
        change: Change::Whole {
            lines: vec!["hooked".into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    });
    world.step(Transition::Stage {
        file: 0,
        pick: Pick::File,
    });
    world.app.cancel_after_file = Some(marker);
    world.app.deliver(Event::CommitRequested {
        message: "hooked".into(),
        amend: false,
    });
    world.check_decisions();
}

/// R05b: if an outside process aborts the paused rebase on `main` and starts a
/// rebase on another branch `other` paused at the same step (1/2) before
/// `ContinueRequested` reaches `rebase::check`, the shell must refuse on origin
/// mismatch (`R05b:origin`).
#[test]
fn r05b_rebase_control_refuses_swapped_origin() {
    use harness::content::{Change, Eol};
    use invoke_core::{Event, Oid, RebaseAction, RebasePlan, RebaseState};
    use std::path::Path;

    let editor = Path::new(env!("CARGO_BIN_EXE_harness-rebase-editor"));
    let mut world = World::with_rebase_editor(Some(editor));
    let whole = |text: &str| Change::Whole {
        lines: vec![text.into()],
        eol: Eol::Lf,
        final_newline: true,
    };
    // Make a shared commit `c1`, then diverge `main` (`m2`) and `other` (`o2`).
    // Both `edit c1; pick <tip>` rebases pause at the exact same `HEAD` (`c1`)
    // and index, differing only in `rebase-merge/{head-name,orig-head}`, so
    // `precondition::check` passes and only `rebase::check` (`R05b:origin`)
    // refuses.
    let base = world.app.repo.git(&["rev-parse", "HEAD"]).text();
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("c1"),
    });
    world.step(Transition::OutsideCommitAll {
        message: "c1".into(),
    });
    let c1 = world.app.repo.git(&["rev-parse", "HEAD"]).text();
    world.step(Transition::WriteFile {
        file: 0,
        change: whole("m2"),
    });
    world.step(Transition::OutsideCommitAll {
        message: "m2".into(),
    });
    assert!(
        world
            .app
            .repo
            .git(&["checkout", "-q", "-b", "other", &c1])
            .ok
    );
    world.app.repo.write("a.txt", "o2\n");
    assert!(world.app.repo.git(&["commit", "-q", "-am", "o2"]).ok);
    assert!(world.app.repo.git(&["checkout", "-q", "main"]).ok);
    world.app.everything_changed();

    // Start an interactive rebase on `main` that pauses for edit at step 1/2.
    let listing = world
        .app
        .repo
        .git(&["rev-list", "--first-parent", "-n", "3", "HEAD"])
        .text();
    let mut ids: Vec<_> = listing.lines().rev().collect();
    let upstream = ids.remove(0);
    assert_eq!(upstream, base);
    let plan = RebasePlan::new(
        Oid::from_hex(upstream).unwrap(),
        vec![
            (Oid::from_hex(ids[0]).unwrap(), RebaseAction::Edit),
            (Oid::from_hex(ids[1]).unwrap(), RebaseAction::Pick),
        ],
    )
    .unwrap();
    world.app.deliver(Event::RebasePlanEdited(plan));
    world.app.deliver(Event::RebaseStartRequested);
    assert!(matches!(world.app.state.rebase, RebaseState::Paused(_)));
    let paused_index = std::fs::read(world.app.repo.paths.git_dir.join("index")).unwrap();

    // Arm the window: right after core plans `ContinueRequested` on `main`'s
    // rebase (`R05a` passes) and before `runner.run` checks disk (`R05b`),
    // abort `main`'s rebase and start an edit rebase on `other` paused at the
    // same commit `c1` (step 1/2), keeping identical `.git/index` bytes so
    // `precondition::check` passes and only `rebase::check` catches the origin
    // mismatch (`R05b:origin`).
    world.app.before_next_shell = Some(Box::new(move |repo| {
        assert!(repo.git(&["rebase", "--abort"]).ok);
        assert!(repo.git(&["checkout", "-q", "other"]).ok);
        let o_listing = repo
            .git(&["rev-list", "--first-parent", "-n", "3", "HEAD"])
            .text();
        let mut o_ids: Vec<_> = o_listing.lines().rev().collect();
        let o_up = o_ids.remove(0);
        let todo_path = repo.paths.workdir.with_file_name("other-todo");
        std::fs::write(
            &todo_path,
            format!("edit {}\npick {}\n", o_ids[0], o_ids[1]),
        )
        .unwrap();
        let todo_arg = todo_path.display().to_string().replace('\\', "/");
        let editor = format!(
            "sh -c 'cp \"$1\" \"$2\"' _ {}",
            harness::gitdir::quote(&todo_arg)
        );
        let mut cmd = std::process::Command::new("git");
        cmd.current_dir(&repo.paths.workdir)
            .args(["rebase", "-i", o_up])
            .env("GIT_SEQUENCE_EDITOR", editor);
        for (k, v) in &repo.env {
            cmd.env(k, v);
        }
        let out = cmd.output().expect("start outside rebase on other");
        assert!(out.status.success(), "outside rebase failed: {out:?}");
        std::fs::write(repo.paths.git_dir.join("index"), &paused_index).unwrap();
    }));

    world.app.deliver(Event::ContinueRequested);
    world.check_decisions();
}

/// R03a regression: undoing a switch back to a non-`main` branch (`topic`,
/// branch id 1 -> ref id `2 + 2*1 = 4`) must agree with `REF.bend`
/// `branch_ref` when choosing `HeadRestore::Symbolic` vs `HeadRestore::Branch`.
#[test]
fn r03a_undo_switch_back_to_non_main_branch_matches_branch_ref() {
    use harness::transition::BranchSel;
    let mut world = World::new();
    world.step(Transition::CreateBranch {
        name: 2,
        switch: true,
        start_back: false,
    });
    world.step(Transition::SwitchBranch {
        name: BranchSel::Existing(0),
    });
    world.step(Transition::Undo);
    world.check_decisions();
}

/// R04b:atomic canary: a `Failed` run that landed on disk without entering a
/// new or changed conflict (`conflicted = false`) is refused as `R04b:atomic`.
#[test]
fn r04b_atomic_canary_refuses_non_conflict_landed_failure() {
    if !cfg!(target_os = "linux") || harness::bend::bend_available().is_none() {
        return;
    }
    let run = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/bend/decisions/RUN.bend");
    // kind 7: cancel_sent=0, landed=1, conflicted=0, report=2(Failed), pending=1(Taken), app=1(Prune)
    let case = vec![7, 0, 1, 0, 2, 1, 1];
    let input = harness::record::frame(harness::record::MODE_DECISIONS, &[case]);
    let verdicts = harness::bend::run(&run, &input, 1);
    assert_eq!(
        verdicts[0],
        harness::bend::Verdict::Fail("R04b:atomic".into()),
        "expected R04b:atomic failure, got {:?}",
        verdicts[0]
    );
}

/// R03a regression: an aborted interactive rebase that started on a current
/// undo point re-anchors `top.after_index` (`step.rs` `settle_rebase`), so a
/// subsequent `Undo` succeeds and matches Bend `R03a`.
#[test]
fn r03a_undo_after_aborted_rebase_reanchors_index() {
    use harness::content::{Change, Eol};
    use harness::transition::{RebaseEnd, RebaseShape};
    use std::path::Path;

    let editor = Path::new(env!("CARGO_BIN_EXE_harness-rebase-editor"));
    let mut world = World::with_rebase_editor(Some(editor));
    let whole = |text: &str| Change::Whole {
        lines: vec![text.into()],
        eol: Eol::Lf,
        final_newline: true,
    };
    for (text, msg) in [("one", "c1"), ("two", "c2")] {
        world.step(Transition::WriteFile {
            file: 0,
            change: whole(text),
        });
        world.step(Transition::Stage {
            file: 0,
            pick: Pick::File,
        });
        world.step(Transition::Commit {
            message: msg.into(),
            amend: false,
        });
    }
    world.step(Transition::InteractiveRebase {
        count: 2,
        shape: RebaseShape::Edit,
        end: RebaseEnd::Abort,
    });
    world.step(Transition::Undo);
    world.check_decisions();
}

/// P21 (Finding B, Law 8): when `SnapshotForUndo` fails (e.g. `HoldLock`
/// before the snapshot), `ApplyPatchToIndex` must be skipped so `.git/index`
/// is not modified without an undo point once the lock clears.
#[test]
fn p21_failed_undo_snapshot_skips_index_patch() {
    use harness::app::Outside;
    use harness::content::{Change, Eol};

    let mut world = World::new();
    world.step(Transition::WriteFile {
        file: 0,
        change: Change::Whole {
            lines: vec!["staged-or-not".into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    });
    let tree_before = world.app.repo.git(&["write-tree"]).text();
    world.step(Transition::InWindow {
        write: Box::new(Transition::Stage {
            file: 0,
            pick: Pick::Hunk(0),
        }),
        outside: Outside::HoldLock,
        before_snapshot: true,
    });
    let tree_after = world.app.repo.git(&["write-tree"]).text();
    assert_eq!(
        tree_after, tree_before,
        "index must stay untouched when SnapshotForUndo failed"
    );
    world.check_decisions();
}

/// WIRE kind 13 for index files named by a small number (0: absent): the
/// index around the undone operation, the one the next point expected, the
/// one read after the undo, and the app's answer.
fn r03d_case(effect: u64, around: [u64; 4], app: u64) -> Vec<u64> {
    let mut ns = vec![13, effect];
    for index in around.into_iter().chain([app]) {
        match index {
            0 => ns.push(0),
            body => ns.extend([1, body, 0]),
        }
    }
    ns
}

fn r03d_verdicts(cases: &[Vec<u64>]) -> Option<Vec<harness::bend::Verdict>> {
    if !cfg!(target_os = "linux") {
        println!("SKIPPED: R03d: the Bend checks run on Linux only");
        return None;
    }
    // Prints its own skip line when Bend is missing or turned off.
    harness::bend::bend_available()?;
    let run = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/bend/decisions/RUN.bend");
    let input = harness::record::frame(harness::record::MODE_DECISIONS, cases);
    Some(harness::bend::run(&run, &input, cases.len()))
}

/// R03d: `undo::next_after_index` answers like the reference for every index
/// effect and every way four index files can be equal or not. Generated
/// sequences never make the points saved before P18, so only this test and
/// `undo_props` cover them.
#[test]
fn r03d_next_after_index_matches_the_reference() {
    use invoke_core::{
        HeadTarget, IndexEffect, IndexId, Oid, OpId, Reversal, Reversible, UndoEntry, UndoPoint,
    };
    let id = |index: u64| match index {
        0 => IndexId::Absent,
        body => IndexId::Checksum(Oid::from_hex(&format!("{body:040x}")).unwrap()),
    };
    let mut cases = Vec::new();
    for effect in [
        IndexEffect::Rewrites,
        IndexEffect::RestoreBytes,
        IndexEffect::Untouched,
        IndexEffect::RewritesTree,
    ] {
        for n in 0..4u64.pow(4) {
            let around = [n % 4, n / 4 % 4, n / 16 % 4, n / 64];
            let [before, left, after, now] = around;
            let undone = UndoEntry {
                point: UndoPoint {
                    op: OpId(1),
                    label: String::new(),
                    head: HeadTarget::Detached,
                    refs: Vec::new(),
                    index: id(before),
                    index_effect: effect,
                    reverse: Reversal::Refs,
                },
                tree: Oid::from_hex(&"a".repeat(40)).unwrap(),
                after_refs: Vec::new(),
                after_index: id(after),
                after_head: HeadTarget::Detached,
                reversible: Reversible::Yes,
            };
            let app = invoke_core::undo::next_after_index(&undone, &id(left), &id(now));
            let app = (0..4).find(|index| id(*index) == app).unwrap();
            cases.push(r03d_case(harness::record::effect(effect), around, app));
        }
    }
    let Some(verdicts) = r03d_verdicts(&cases) else {
        return;
    };
    for (case, verdict) in cases.iter().zip(verdicts) {
        assert_eq!(verdict, harness::bend::Verdict::Ok, "{case:?}");
    }
}

/// R03d canary: the old behaviour (the next point takes whatever index is on
/// disk after an undo) is refused, for each effect.
#[test]
fn r03d_canary_refuses_a_reanchor_over_an_outside_change() {
    // The next point left 1; outside made it 2 before the undone operation,
    // which left 3; its undo put 2 back.
    let cases: Vec<_> = (0..4).map(|e| r03d_case(e, [2, 1, 3, 2], 2)).collect();
    let Some(verdicts) = r03d_verdicts(&cases) else {
        return;
    };
    for (case, verdict) in cases.iter().zip(verdicts) {
        assert_eq!(
            verdict,
            harness::bend::Verdict::Fail("R03d".into()),
            "{case:?}"
        );
    }
}

/// R01, a part staged or unstaged (class 5) and a part discarded (class 6)
/// with `HEAD` on another commit than expected and the same index: only the
/// first may be refused, and must be. The app's old answer (let it through)
/// is the canary.
#[test]
fn r01_a_patch_to_the_index_needs_the_expected_head() {
    if !cfg!(target_os = "linux") || harness::bend::bend_available().is_none() {
        return;
    }
    let (refused, ran) = (0, 2);
    // Branch 0 expected at commit 1 and found at `found`; index file 1.
    let case = |class: u64, found: u64, app: u64| -> Vec<u64> {
        let mut ns = vec![2, class, 0, 0, 1, 1, 1, 0]; // expected HEAD, index
        ns.extend([0, 0]); // no refs, no stash
        match class {
            6 => ns.extend([1, 1, 7, 0, 1, 7, 0]), // the file as expected
            _ => ns.push(0),
        }
        ns.push(0); // no rebase
        ns.extend([0, 0, 0, found, 1, 1, 0]); // no lock, HEAD, index
        ns.extend([0, 0, 0]); // clean, no refs, no stash
        ns.push(app);
        ns
    };
    let cases = [
        case(5, 1, ran),
        case(5, 2, refused),
        case(5, 2, ran),
        case(6, 2, ran),
    ];
    let run = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../specs/bend/decisions/RUN.bend");
    let input = harness::record::frame(harness::record::MODE_DECISIONS, &cases);
    let verdicts = harness::bend::run(&run, &input, cases.len());
    use harness::bend::Verdict;
    assert_eq!(verdicts[0], Verdict::Ok, "HEAD as expected");
    assert_eq!(verdicts[1], Verdict::Ok, "HEAD moved, refused");
    assert!(
        matches!(verdicts[2], Verdict::Fail(_)),
        "the canary got {:?}, not fail",
        verdicts[2]
    );
    assert_eq!(verdicts[3], Verdict::Ok, "a discard ignores HEAD");
}
