//! Deterministic Model 4 traces for `--continue` when the conflict was
//! resolved to exactly what HEAD already has (`rebase_flow.qnt`, `KContinue`).
//!
//! - Cherry-pick and revert: git does not make the empty commit by itself; it
//!   exits 1 and stays paused. Skip, abort or `git commit --allow-empty` ends
//!   it; the test aborts, the only one of these the app offers here.
//! - Merge: git makes the merge commit, so that outcome stays a success.
//!
//! `cargo xtask trace-check` records these runs and TLC checks them against
//! the model, so the outcome is covered on every run, not when a random
//! sequence of `model_based.rs` happens to reach it.

use harness::app::Outcome;
use harness::content::{Change, Eol};
use harness::trace::OutsideKind;
use harness::transition::Transition;
use harness::world::World;
use invoke_core::{Area, Event, Oid, RepoPath, ResolveChoice};

const FILE: &str = "a.txt";

/// Commits `text` as the whole content of `FILE`.
fn commit(world: &mut World, text: &str) {
    world.step(Transition::WriteFile {
        file: 0,
        change: Change::Whole {
            lines: vec![text.into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    });
    world.step(Transition::OutsideCommitAll {
        message: text.into(),
    });
}

/// Resolves the conflict in `FILE` to the version HEAD has, then continues.
fn resolve_to_head_and_continue(world: &mut World) -> Outcome {
    let app = &mut world.app;
    let ours = app.repo.git(&["show", &format!("HEAD:{FILE}")]).text();
    app.repo.write(FILE, &format!("{ours}\n"));
    app.record_outside(OutsideKind::WorktreeEdit);
    app.disk_changed(&[Area::Worktree]);
    let resolved = app.request(Event::ResolveFileRequested {
        path: RepoPath(FILE.into()),
        choice: ResolveChoice::Manual,
    });
    assert_eq!(resolved, Outcome::Succeeded);
    assert!(
        app.repo.git(&["diff", "--cached", "--quiet", "HEAD"]).ok,
        "the resolution must leave nothing to commit"
    );
    app.request(Event::ContinueRequested)
}

/// Commits `one`, `two` and `three` to the same line, then picks `one` or
/// reverts `two` on top of `three`. Both conflict.
fn stays_paused(revert: bool, marker: &str) {
    let mut world = World::new();
    for text in ["one", "two", "three"] {
        commit(&mut world, text);
    }
    let git = |world: &World, rev: &str| world.app.repo.git(&["rev-parse", "-q", "--verify", rev]);
    let head = git(&world, "HEAD").text();
    let target = if revert { "HEAD~1" } else { "HEAD~2" };
    let oid = Oid::from_hex(&git(&world, target).text()).expect("a commit id");
    let started = world.app.request(if revert {
        Event::RevertRequested(oid)
    } else {
        Event::CherryPickRequested(oid)
    });
    assert!(matches!(started, Outcome::Failed(_)), "got {started:?}");

    let continued = resolve_to_head_and_continue(&mut world);
    assert!(
        matches!(continued, Outcome::Failed(_)),
        "git refuses the empty commit, got {continued:?}"
    );
    assert!(git(&world, marker).ok, "{marker} must still be there");
    assert_eq!(git(&world, "HEAD").text(), head, "HEAD must not move");

    let aborted = world.app.request(Event::AbortRequested);
    assert_eq!(aborted, Outcome::Succeeded);
    assert!(!git(&world, marker).ok, "abort must end it");
    assert!(world.app.is_idle());
}

#[test]
fn empty_cherry_pick_continue_fails_and_stays_paused() {
    stays_paused(false, "CHERRY_PICK_HEAD");
}

#[test]
fn empty_revert_continue_fails_and_stays_paused() {
    stays_paused(true, "REVERT_HEAD");
}

/// The control case: the same resolution of a merge does commit.
#[test]
fn merge_continue_with_no_changes_succeeds() {
    let mut world = World::new();
    commit(&mut world, "main");
    world.step(Transition::CreateBranch {
        name: 1,
        switch: true,
        start_back: true,
    });
    commit(&mut world, "ours");
    let merged = world.app.repo.git(&["merge", "main"]);
    assert!(!merged.ok, "both sides changed {FILE}");
    world.app.record_outside(OutsideKind::OutsideMerge);
    world.app.everything_changed();

    let continued = resolve_to_head_and_continue(&mut world);
    assert_eq!(continued, Outcome::Succeeded);
    let git = |rev: &str| world.app.repo.git(&["rev-parse", "-q", "--verify", rev]);
    assert!(!git("MERGE_HEAD").ok, "the merge is over");
    assert!(git("HEAD^2").ok, "git made the merge commit");
    assert!(world.app.is_idle());
}
