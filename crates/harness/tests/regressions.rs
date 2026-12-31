//! Sequences that once failed, kept as fixed regression tests: the real core
//! and shell on one repo, plain git on the twin.

use harness::app::{Outcome, Outside};
use harness::content::{Change, Eol, FILES};
use harness::transition::{
    BranchSel, Pick, RebaseEnd, RebaseShape, ReplayEnd, Target, Transition as T,
};
use harness::world::World;
use invoke_core::{Refusal, UndoMoved};
use std::path::Path;

fn run(steps: Vec<T>) -> World {
    let mut world = World::new();
    for step in steps {
        world.step(step);
    }
    world
}

fn write(file: usize, text: &str) -> T {
    T::WriteFile {
        file,
        change: Change::Whole {
            lines: vec![text.into()],
            eol: Eol::Lf,
            final_newline: true,
        },
    }
}

fn commit(text: &str) -> Vec<T> {
    vec![
        write(0, text),
        T::Stage {
            file: 0,
            pick: Pick::File,
        },
        T::Commit {
            message: text.into(),
            amend: false,
        },
    ]
}

/// `git add a.txt` in a terminal, of new bytes (the first byte becomes `#`).
/// The app's write around it is refused, so only the outside action lands.
fn outside_stage() -> T {
    T::InWindow {
        write: Box::new(T::StashSave {
            include_untracked: false,
            message: String::new(),
        }),
        outside: Outside::RestageSameSize,
        before_snapshot: false,
    }
}

fn staged(world: &World) -> String {
    world.app.repo.git(&["show", ":a.txt"]).text()
}

/// The commit `commit("two")` made is undone only over the index it left.
/// `between` are app actions after the outside `git add`, the last of which
/// the first undo reverses; the second undo must then be refused.
fn second_undo_is_refused(between: Vec<T>) {
    let mut steps = commit("two");
    steps.push(outside_stage());
    steps.extend(between);
    steps.push(T::Undo);
    let mut world = run(steps);
    assert_eq!(world.app.outcome(), Outcome::Succeeded, "the first undo");
    let head = world.app.repo.git(&["rev-parse", "HEAD"]).text();
    let kept = staged(&world);
    assert!(
        kept.starts_with('#'),
        "the outside stage is there: {kept:?}"
    );

    world.step(T::Undo);
    assert_eq!(
        world.app.outcome(),
        Outcome::Refused(Refusal::Changed(UndoMoved::Index)),
        "the second undo"
    );
    assert_eq!(staged(&world), kept, "the outside stage was dropped");
    assert_eq!(world.app.repo.git(&["rev-parse", "HEAD"]).text(), head);
    world.check_decisions();
}

/// Law 8: undoing an unstage puts the outside `git add` back; undoing the
/// commit below it would then drop what was staged in the terminal.
#[test]
fn a_second_undo_is_refused_after_an_outside_stage() {
    second_undo_is_refused(vec![
        T::Unstage {
            file: 0,
            pick: Pick::File,
        },
        write(0, "newer edit, not staged"),
    ]);
}

/// The same with a discard in between, whose undo never touches the index.
#[test]
fn a_second_undo_is_refused_after_an_outside_stage_and_a_discard() {
    second_undo_is_refused(vec![
        write(1, "junk"),
        T::Discard {
            file: 1,
            pick: Pick::File,
        },
    ]);
}

/// The shape the model-based test found: both branch tips have the same
/// tree, and the operation below is a branch switch.
#[test]
fn a_second_undo_is_refused_over_a_branch_switch() {
    let mut world = run(vec![
        T::InWindow {
            write: Box::new(T::CreateBranch {
                name: 2,
                switch: false,
                start_back: false,
            }),
            outside: Outside::OutsideCommit,
            before_snapshot: false,
        },
        T::CreateBranch {
            name: 1,
            switch: true,
            start_back: true,
        },
        outside_stage(),
        T::Unstage {
            file: 0,
            pick: Pick::File,
        },
        T::Undo,
        T::Undo,
    ]);
    assert_eq!(
        world.app.outcome(),
        Outcome::Refused(Refusal::Changed(UndoMoved::Index))
    );
    world.step(T::Undo);
    world.check_decisions();
}

/// Every operation of `steps` is undone, newest first.
fn undoes_to_the_end(steps: Vec<T>, points: usize) {
    let mut world = run(steps);
    assert_eq!(world.app.state.undo.entries.len(), points);
    for left in (0..points).rev() {
        world.step(T::Undo);
        assert_eq!(world.app.outcome(), Outcome::Succeeded, "{left} left");
        assert_eq!(world.app.state.undo.entries.len(), left);
    }
    world.check_decisions();
}

/// With nothing changed outside the app, undo walks back through every
/// operation, a discard and a new branch included.
#[test]
fn a_chain_of_undos_runs_to_the_end() {
    let mut steps = commit("two");
    steps.extend([
        write(0, "three"),
        T::Stage {
            file: 0,
            pick: Pick::File,
        },
        T::Unstage {
            file: 0,
            pick: Pick::File,
        },
        write(1, "junk"),
        T::Discard {
            file: 1,
            pick: Pick::File,
        },
        T::CreateBranch {
            name: 1,
            switch: true,
            start_back: false,
        },
    ]);
    undoes_to_the_end(steps, 6);
}

/// `git switch` to a branch on the same commit writes the index file again
/// (cache-tree) with the same entries. That is the app's own change: the
/// stage below is still undone.
#[test]
fn a_stage_below_a_switch_on_the_same_commit_is_undone() {
    let steps = vec![
        T::CreateBranch {
            name: 1,
            switch: false,
            start_back: false,
        },
        write(0, "two"),
        T::Stage {
            file: 0,
            pick: Pick::File,
        },
        T::SwitchBranch {
            name: BranchSel::Existing(0),
        },
    ];
    undoes_to_the_end(steps, 3);
}

/// The same switch, with an outside `git add` right before or after it: the
/// stage below is not undone over it.
#[test]
fn a_stage_below_a_switch_is_not_undone_over_an_outside_stage() {
    for before_switch in [true, false] {
        let switch = T::CreateBranch {
            name: 1,
            switch: true,
            start_back: false,
        };
        let mut steps = vec![
            write(1, "two"),
            T::Stage {
                file: 1,
                pick: Pick::File,
            },
        ];
        steps.extend(if before_switch {
            [outside_stage(), switch]
        } else {
            [switch, outside_stage()]
        });
        steps.push(T::Undo);
        let mut world = run(steps);
        assert_eq!(world.app.outcome(), Outcome::Succeeded, "undo the switch");
        world.step(T::Undo);
        assert_eq!(
            world.app.outcome(),
            Outcome::Refused(Refusal::Changed(UndoMoved::Index)),
            "outside stage before the switch: {before_switch}"
        );
        assert!(staged(&world).starts_with('#'));
        world.check_decisions();
    }
}

/// Detached `HEAD`, a file staged in the app, then a branch on the same commit
/// (made there, or switched to). `between` happens before the undo of that,
/// which has to go through.
fn undone_to_a_detached_head(create: bool, between: impl Fn(&mut World)) -> World {
    let mut steps = commit("two");
    if !create {
        steps.push(T::CreateBranch {
            name: 1,
            switch: false,
            start_back: false,
        });
    }
    steps.extend([
        T::OutsideCheckout {
            target: Target::Detach,
        },
        write(1, "staged in the app"),
        T::Stage {
            file: 1,
            pick: Pick::File,
        },
        if create {
            T::CreateBranch {
                name: 2,
                switch: true,
                start_back: false,
            }
        } else {
            T::SwitchBranch {
                name: BranchSel::Existing(0),
            }
        },
    ]);
    let mut world = run(steps);
    assert_eq!(world.app.outcome(), Outcome::Succeeded, "the switch");
    between(&mut world);
    world.step(T::Undo);
    assert_eq!(world.app.outcome(), Outcome::Succeeded, "undo the switch");
    let head = world.app.repo.git(&["rev-parse", "--abbrev-ref", "HEAD"]);
    assert_eq!(head.text().trim(), "HEAD", "detached again");
    world
}

/// The undo of the stage below is refused, and changes nothing: not `HEAD`,
/// not the index file, not the files.
fn next_undo_is_refused(world: &mut World) {
    let seen = |world: &World| {
        let repo = &world.app.repo;
        let index = std::fs::read(repo.paths.git_dir.join("index")).unwrap();
        let files = ["a.txt", FILES[1]].map(|path| repo.read(path));
        (index, files, repo.git(&["rev-parse", "HEAD"]).text())
    };
    let before = seen(world);
    world.step(T::Undo);
    assert_eq!(
        world.app.outcome(),
        Outcome::Refused(Refusal::Changed(UndoMoved::Index))
    );
    assert!(seen(world) == before, "a refused undo changed something");
    let app_stage = world
        .app
        .repo
        .git(&["show", &format!(":{}", FILES[1])])
        .text();
    assert_eq!(app_stage.trim(), "staged in the app");
    world.check_decisions();
}

/// With no change outside, the stage below is undone from a detached `HEAD`
/// too.
#[test]
fn a_stage_below_a_switch_from_a_detached_head_is_undone() {
    for create in [true, false] {
        let mut world = undone_to_a_detached_head(create, |_| {});
        world.step(T::Undo);
        assert_eq!(world.app.outcome(), Outcome::Succeeded, "create: {create}");
        let staged = world.app.repo.git(&["diff", "--cached", "--name-only"]);
        assert_eq!(staged.text(), "", "the stage is undone");
        world.check_decisions();
    }
}

/// A tracked file saved again unchanged: going back to the detached `HEAD` is
/// a checkout, which refreshes the index file, so the next undo is refused
/// although nothing was staged outside. A limit, and a safe one: nothing is
/// lost.
#[test]
fn a_save_before_an_undo_to_a_detached_head_refuses_the_next_undo() {
    for create in [true, false] {
        let mut world = undone_to_a_detached_head(create, |world| {
            let long_ago = std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000_000);
            std::fs::File::options()
                .write(true)
                .open(world.app.repo.full("a.txt"))
                .unwrap()
                .set_modified(long_ago)
                .unwrap();
            world.step(T::Refresh);
        });
        next_undo_is_refused(&mut world);
    }
}

/// The same with a real `git add` outside: refused, and that stage is kept.
#[test]
fn an_outside_stage_is_kept_after_an_undo_to_a_detached_head() {
    for create in [true, false] {
        let mut world = undone_to_a_detached_head(create, |world| {
            world.step(outside_stage());
        });
        next_undo_is_refused(&mut world);
        assert!(staged(&world).starts_with('#'), "the outside stage is kept");
    }
}

/// An untracked `a.txt` blocks the replay of a commit that adds it: git puts
/// the commit back on the todo list and counts one step more on every
/// `--continue` and `--skip`, so the step number moves while nothing does.
/// The driver has to see that and abort; the app does what git does.
#[test]
fn a_rebase_blocked_by_an_untracked_file_is_seen_as_stuck() {
    let editor = Path::new(env!("CARGO_BIN_EXE_harness-rebase-editor"));
    let mut world = World::with_rebase_editor(Some(editor));
    for (commit, revert) in [(0, true), (1, false), (2, true)] {
        world.step(T::Replay {
            commit,
            revert,
            end: ReplayEnd::OutsideAbort {
                then_continue: false,
            },
        });
    }
    world.step(write(0, "untracked"));
    world.step(T::InteractiveRebase {
        count: 3,
        shape: RebaseShape::Squash,
        end: RebaseEnd::Continue,
    });
    assert_eq!(world.app.outcome(), Outcome::Succeeded, "the abort");
    world.check_decisions();
}

/// The app unstages while a terminal commits what was staged. The
/// intent-to-add entry keeps `git commit` from rewriting the index file, so
/// only `HEAD` says that the diff the patch came from is old; applied, the
/// patch would stage a reversal of the new commit.
#[test]
fn an_unstage_is_refused_when_an_outside_commit_left_the_index_alone() {
    let world = run(vec![
        outside_stage(),
        T::OutsideIntentToAdd,
        T::InWindow {
            write: Box::new(T::Unstage {
                file: 0,
                pick: Pick::File,
            }),
            outside: Outside::OutsideCommit,
            before_snapshot: false,
        },
    ]);
    assert!(
        matches!(
            world.app.outcome(),
            Outcome::Failed(failure)
                if failure.class == invoke_core::ErrorClass::PreconditionChanged
        ),
        "{:?}",
        world.app.outcome()
    );
    let staged = world.app.repo.git(&["diff", "--cached", "--stat"]).text();
    assert_eq!(staged, "", "a reversal of the outside commit is staged");
    world.check_decisions();
}
