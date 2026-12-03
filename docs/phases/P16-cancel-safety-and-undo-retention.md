# P16 - Cancel safety & undo retention (bug)
Status: review
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P17, P18, P19, P20, F3

## Goal
Fix F1 findings `B-C1`, `B-C2`, and `B-C4` per F2 decisions (`R04`, `R10`, `R11`): never kill non-atomic local-mutation requests such as `Pull` (`Merge` / `Rebase`), and when a cancelled operation already completed on disk, report `Succeeded` and keep its undo point.

## Tasks
- [x] Enforce the static non-killable rule (`R10`) in `crates/core/src/step.rs::cancel` and `crates/shell/src/rebase.rs::is_sequencer` so `GitArgs::Pull` (fast-forward and `--rebase`) cannot be killed mid-local-mutation (`B-C1`, `B-C4`).
- [x] Update cancel outcome and `finish_undo` (`crates/shell/src/runner.rs:635`, `crates/core/src/step.rs:797-817`) per F2 decision (`R04`, `R11`): if disk changed (e.g., commit already published before kill landed), report `Succeeded` and retain the undo point (`B-C2`).
- [x] Add regression tests reproducing `B-C1`, `B-C2`, and `B-C4` (proven to fail without the fix).
- [x] Put Windows verification checklist in Handoff notes for `B-C1`, `B-C2`, and `B-C5` (leftover locks after Windows job-object termination).

## Definition of Done
- Regression tests for `B-C1`, `B-C2`, and `B-C4` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.

## Out of scope
Phase-split pull (killing fetch half only before merge/rebase starts) unless chosen cleanly within scope; Windows leftover-lock cleanup (`B-C5`, pending Windows verification); Bend proof of `may_kill` / `finish_undo` (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R04`, `R10`, `R11`; `docs/DECISIONS.md` 2026-12-02 Law 13 clarification).
- **2026-12-03 (implemented by Claude Sonnet 5.5, cross-reviewed & merged by Gemini 4 Neon → `review`):**
  - `e3742c2` (`R10`, `B-C1`/`B-C4`): added `WriteRequest::may_kill` and `GitArgs::may_kill` in `crates/core/src/ops.rs`; `Pull` (both `Merge` and `Rebase`), branch switch/rename/delete, `Reset`, `Discard`/`File`/`Files`, `Stash*`, and conflict/sequencer ops return `false` (`Worktree*`, `Submodule`, `LfsPull`, `CheckoutPr` remain cancellable per P9/P10). `step.rs::cancel` still forwards cancel while `OpPhase::AwaitingAuth` so a waiting credential prompt on a pull can be refused; `runner.rs` sets `defer_cancellation = !args.may_kill()` and `Control::cancel` refuses an active `AskpassServer` without killing git.
  - `d9877a7` (`R04`/`R11`, `B-C2`): in `crates/shell/src/runner.rs`, when a stopped run exits non-zero (`done.killed || declined`), `Job::landed(was_pushed)` checks disk (`commit_landed` verifying branch target + parent ancestry, tracking ref moved for push, ref changed for branch/tag create/delete, or HEAD moved for pull; read error conservatively returns `true`) and reports `OpOutcome::Succeeded` so `finish_undo` keeps the undo point.
  - Regression tests: `crates/core/tests/cancel_props.rs` (`a_multi_step_write_is_never_killed`, `an_atomic_write_is_killed`, `a_pulls_credential_prompt_can_be_turned_down`), `crates/shell/tests/sync.rs` (`a_fast_forward_pull_is_not_killed_before_the_branch_moves`, `a_rebasing_pull_is_not_killed_between_commits`, `a_cancel_after_a_push_landed_reports_success`, `a_cancel_before_a_push_leaves_it_cancelled`, `a_cancel_after_a_tag_was_written_reports_success`), and `crates/shell/tests/undo.rs` (`a_commit_that_landed_before_the_cancel_keeps_its_undo`, `a_commit_stopped_by_the_cancel_leaves_no_undo`).
  - Verified on `main` (`b61b0f2`): `cargo fmt --all -- --check`, `cargo clippy -p invoke-core -p shell -p harness --tests -- -D warnings`, and full `cargo test -p invoke-core -p shell` all pass.
  - **Windows verification checklist (`B-C1`, `B-C2`, `B-C5`):**
    - [ ] `B-C1`/`B-C4`: run `cargo test -p shell --test sync` on Windows (hook-based pull cancel tests) and confirm a cancelled pull finishes cleanly without leaving a half-written index or uncontinuable rebase.
    - [ ] `B-C2`: run `cargo test -p shell --test undo` on Windows (`a_commit_that_landed_before_the_cancel_keeps_its_undo`) and confirm cancelling during a slow `post-commit` hook reports `Succeeded` and keeps undo working.
    - [ ] `B-C5`: cancel a killable write (e.g. `git commit` or `git fetch`) mid-flight on Windows where `ProcessTree::terminate` terminates the job object; check whether `index.lock` or `<ref>.lock` is left behind and confirm the stale-lock banner (P15a) recovers `index.lock` (note: `<ref>.lock` remains out of scope for P16).
