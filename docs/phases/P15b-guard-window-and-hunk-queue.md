# P15b - Check-then-spawn guard gap, collision classification & hunk stale-diff (bug)
Status: review
Depends on: F2, P15a
Parallel-safe with: P13, P14, P16, P17, P19, P20, F3

## Goal
Fix F1 findings `A1`, `A2`, `A4`, `A5`, and `B-R3`: close or bound the check-then-spawn window on hunk staging and commit, classify outside apply collisions as `PreconditionChanged` rather than `ErrorClass::Bug`, and prevent false `StaleDiff` refusals on rapid user hunk staging.

## Tasks
- [x] Decide and document commit locking design before coding: closing `A2` completely for `git commit` requires either plumbing (`write-tree`/`commit-tree` + `update-ref <old>` under `IndexLock`) or explicitly bounding what `CommitRequested` pins (`based_on` + re-check); record the design choice in `docs/DECISIONS.md`.
- [x] Close the check-then-spawn window in `crates/shell/src/staging.rs` (`apply_outcome`: private index + `IndexLock`, matching `write_paths`) so hunk staging cannot apply onto a moved index (`A1`).
- [x] Re-check `index_id` after a failed `git apply` in `crates/shell/src/staging.rs:297` so outside collisions map to `ErrorClass::PreconditionChanged` instead of `ErrorClass::Bug` (`A5`), and narrow non-collision `write_paths` failures (`staging.rs:74, 191`) so unrelated errors do not trigger collision retries.
- [x] Address false `StaleDiff` on rapid consecutive hunk staging or staging during our own commit (`A4`: gate hunk clicks on `settled` in `crates/app` or distinguish our own index writes).
- [x] Add regression tests reproducing `A1`, `A2`, `A4`, and `A5` (proven to fail without the fix).

## Definition of Done
- Regression tests for `A1`, `A2`, `A4`, and `A5` fail without the fix and pass with it (`cargo test -p invoke-core -p shell -p harness`).
- `cargo xtask check --core` passes.
- Updated `specs/quint/explore/a-queue/queue_guard.qnt` maintenance status recorded.

## Out of scope
Stale-lock removal and `index.skipHash` (`P15a`). Whole-file retry trade-off `A3`/`D2` (`docs/DECISIONS.md` 2026-12-01). Trace validation in CI (`F5`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R12`, `R15`, `R17`).
- Design decision required at phase start for `A2` (`git commit` takes `index.lock` itself; plumbing redesign vs bounded guard).

### P15b handoff (2026-12-03)

**A2 design (DECISIONS 2026-12-03).** `GitArgs::Commit` runs in `runner.rs::run_commit`: our `IndexLock` on `.git/index` is held from the expected-state check until the index is installed; `git commit` (system git, hooks intact) runs with `GIT_INDEX_FILE` on a private copy in `ScratchDir::for_index`; the copy is installed with `IndexLock::replace` after `still_holds` when the commit landed (`Succeeded`, including a cancel that lost the race), and discarded otherwise. Checked with real git 2.43 before coding: a `pre-commit` hook that `git add`s is committed; amend, unborn first commit and merge conclusion work; an outside `git commit --allow-empty` is refused on `index.lock`. Note git 2.43 itself releases `index.lock` before `pre-commit` and re-reads the index after it, so plain git had a window as wide as the hook. Residual boundaries (recorded in DECISIONS): (1) a hook that unsets `GIT_INDEX_FILE` and writes the real index fails on our lock and is reported `Rejected` by that hook; (2) a lockless ref writer (`git update-ref`) between our check and git reading `HEAD` can still move the parent; (3) **spec gap**: `CommitRequested` carries no request-time `based_on`, so an outside `git add` already read before dispatch is committed. Proposed answer: add `based_on` to `CommitRequested`, gate the commit button on `settled` in the app, and show "staged changes changed, review again" instead of `StaleDiff`; needs app work, so left for a follow-up phase. A failed install after a landed commit is reported `Succeeded` (the commit is on disk, R04); `.git/index` then keeps the committed content minus anything a hook staged.

**A1/A5.** `staging.rs::write_patch` applies the hunk/line patch to a private copy under `IndexLock::acquire_index` (index-only check, as before), re-checks with `IndexLock::still_holds` (lock identity + index id), and installs with `replace`. A failed `git apply` re-checks first: moved → `PreconditionChanged`, else `Bug`. `write_paths`: `PreconditionChanged` now only for a moved disk (lock/index/HEAD guard, worktree shape races via `discard::locate`/`leaf`, Windows `stage_path_guard`, "no longer exists"/"reappeared"); empty paths and bad repo paths → `Bug`; index-shape refusals and "directory or submodule in HEAD" → `Expected`; gix read failures → `Environment`; a failed git run re-checks `still_holds`, then keeps `classify`'s `Environment`/`Auth`, else `Expected`. New helpers in `precondition.rs`: `copy_index`, `read_copy`, `IndexLock::{acquire_index, still_holds}`.

**A4.** Pure `RepoState::diff_is_current(&IndexId)` (nothing running/queued, fresh read, same index). `crates/app/src/repo_view.rs::diff_event` returns early (with `cx.notify()`) for hunk/line stage, unstage and discard clicks when `RepoView::diff_is_current` is false (also requires `Bulk::Idle` and an empty file queue); whole-file toggles and whole-file discard are unchanged. The click is dropped, not queued: its hunk indices belong to the old diff. A hunk discard confirmed after a write of ours started can still be refused as stale (dialog path not gated); left as is.

**Tests (fail with a planted revert, pass with the fix).**
- A1: `shell/tests/staging.rs::a_hunk_stage_holds_the_lock_so_an_outside_add_cannot_land_under_it` (replay R4, git wrapper runs `git add b.txt` at the first `git apply`).
- A5: `a_patch_that_fails_because_the_index_moved_is_a_collision_not_a_bug` (R7, lock-ignoring writer), `a_whole_file_stage_git_refuses_is_not_a_collision` (failing required clean filter → `Expected`), `a_whole_file_stage_of_no_paths_or_a_bad_path_is_a_bug`.
- A2: `shell/tests/commit.rs::an_outside_add_in_the_window_is_not_committed` (R3), `an_outside_commit_in_the_window_does_not_become_the_parent` (R3b); `a_pre_commit_hook_that_stages_a_file_still_commits_it` guards the design (passes before and after).
- A4: `core/tests/stage_props.rs::a_diff_is_current_only_when_settled_on_its_own_index` (R1, R1b) and proptest `gated_hunk_clicks_are_never_refused_as_stale` (`progressIfQuiet` with the app's gate).
- The wrapper tests are `#[cfg(unix)]` (shell script `git`).

**`specs/quint/explore/a-queue/queue_guard.qnt` maintenance status: out of sync, not edited (BRIEF change control).** The model still lets `git apply`/`git commit` take the lock themselves after the check, so `writesApplyOnExpectedState`, `commitHasOnlySeenContent` (window variant) and `collisionNeverClassedBug` still fail in the model although the code now holds `IndexLock` from check to install for patch, commit and whole-file writes; `progressIfQuiet` needs the `diff_is_current` gate on hunk clicks modelled. Proposed model change (F3/F5 or a model-update phase): make patch and commit runs `acquire → check → run on private index → install` like whole-file staging, add the hunk-click gate, and keep `commitHasOnlySeenContent` (queue-wait variant) as a known violation until residual (3) is closed. B-R3 (push in the window) is not changed: push does not write the index, and `--force-with-lease` still guards the remote.

**Windows verification checklist (`crates/app` edit not built on Linux).**
1. `cargo xtask check` builds `app` (new `RepoView::diff_is_current`, edited `diff_event`).
2. Stage two hunks of one file quickly: the second click before the diff refreshes does nothing; after the refresh it stages; no "the diff is stale" banner.
3. Start a commit with a slow `pre-commit` hook, click a hunk meanwhile: no stale banner, click is ignored; the hook's `git add` lands in the commit.
4. Commit and hunk stage leave no `.git/.invoke-*` folder and no `index.lock` (Windows file locking on the private index and `IndexLock` share mode).
5. While a commit's hook runs, a terminal `git add` reports `index.lock` exists; after the commit it works.
6. Whole-file stage of a path whose clean filter fails shows git's message once (no silent retry).
7. `whole_file_stage_refuses_a_junction_leaf` (Windows-only) still sees `PreconditionChanged` (unchanged by design).

**Verification (headless Linux, git 2.43).** `cargo fmt --all -- --check`, `cargo clippy -p invoke-core -p shell -p harness --tests -- -D warnings`, `cargo test -p invoke-core -p shell -p harness` and `cargo xtask check --core` pass. A first `xtask check --core` run stopped on a missing `harness` `self_check` binary in the shared target dir; that was a build-artifact problem, not a test failure, and the rerun passed. Planted reverts (old `apply_outcome`; no re-check after a failed apply; git refusals back to `PreconditionChanged`; no-paths and bad-path back to `PreconditionChanged`; commit via plain `run_one`; `diff_is_current` always true) each make their tests fail.
