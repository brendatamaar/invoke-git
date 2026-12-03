# P17 - Conflict/rebase origin, AbortRequested split & pause: Other gate (bug)
Status: review
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P16, P18, P19, P20, F3

## Goal
Fix F1 findings `B-R1`, `B-R2`, and `R22`: carry operation origin in `conflict::Operation` so `Continue`/`Skip`/`Abort` never run on another branch's rebase (Law 9), separate rebase-draft close from conflict-view `Abort`, and prevent `ContinueGate::Ready` from offering a failing Continue on `pause: Other` with staged changes.

## Tasks
- [x] Extend `conflict::Operation` (`crates/core/src/conflict.rs:21`), `check_operation` (`:294`), `request_conflict` (`crates/core/src/step.rs:1632`), and `rebase::check` (`crates/shell/src/rebase.rs:123`) to carry and verify the paused operation's origin (branch + orig-head) (`B-R1`, `R05`).
- [x] Split `Event::AbortRequested` (`crates/core/src/step.rs:147-148`) into distinct events for closing the interactive rebase draft (`crates/app/src/rebase_view.rs`) vs aborting a paused repo operation (`crates/app/src/conflict_view.rs:467`) so an open draft never swallows a conflict-view Abort (`B-R2`, `R21`).
- [x] Update the continue gate for `pause: Other` (`R22`, Area B Missed #6) so `Continue` is not offered as ready when git would refuse it due to unexpected staged state.
- [x] Add regression tests reproducing `B-R1`, `B-R2`, and `R22` (proven to fail without the fix).

## Definition of Done
- Regression tests for `B-R1`, `B-R2`, and `R22` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.
- Windows UI verification checklist recorded in Handoff notes (since `crates/app` event wiring is not built on headless Linux).

## Out of scope
Cancel safety (`P16`). Bend proof of `check_operation` (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R05`, `R21`, `R22`).
- Implemented 2026-12-03:
  - `R05`: `Operation::Rebase` carries `origin: Option<RebaseOrigin>` (so `Operation` is no longer `Copy`); `read.rs` already filled it from `{rebase-merge,rebase-apply}/{head-name,orig-head}`. `check_operation` and `rebase::check` compare the expected origin with disk. `request_conflict` needed no change: it takes `disk.phase.operation()`.
  - `R21`: new `Event::RebaseCancelRequested` (rebase editor Cancel and running view: close the draft, drop the queued run, abort at next pause; never touches an outside operation). `AbortRequested` no longer closes a draft or drops a queued rebase.
  - `R22`: exact git rule (checked on git 2.43): the merge backend without `rebase-merge/message` refuses `--continue` over staged changes. New `RebaseFiles::message`, `RebasePause::NoCommit`, `ContinueGate::StagedChanges`, `ConflictRefusal::StagedChanges`; `continue_gate` now takes `&DiskState`. "`pause: Other` + staged" alone would wrongly block stops where git does continue (message present, or the apply backend).
- Tests: `crates/core/tests/conflict_props.rs` (end of file), `detect.rs` (`no_commit_is_...`), `crates/shell/tests/conflicts.rs` (P17 section). Planted reverts, each failing: origin dropped in `Phase::operation`; origin compare skipped in the shell for outside controls; old `AbortRequested` arm restored; `StagedChanges` arm disabled.
- Spec questions (not guessed, outside this phase):
  - `git am`, merge, cherry-pick and revert still carry no origin (`R05` text, F1 Missed #5): they have no `head-name`/`orig-head`. Proposed: carry the `HEAD` branch plus `MERGE_HEAD`/`CHERRY_PICK_HEAD`/`REVERT_HEAD` (`abort-safety` for am).
  - A rebase restarted from the same branch tip onto another upstream, stopped at the same step, has the same identity. Proposed: add `onto` to `RebaseOrigin`.
- Observed, not fixed:
  - An open "Abort?" confirmation stays open if the paused operation is replaced underneath it; its text updates, and Yes aborts the new one. Proposed: reset `confirm_abort` when `Operation` changes (`conflict_view.rs`, `rebase_view.rs`).
  - `git rebase --continue` also refuses unstaged tracked changes at any stop; the gate still shows Ready.
  - `RebaseState::Reading` with `AbortAtPause` drops the abort without a notice if the next read does not match the origin.
  - `specs/quint/rebase_flow` / the F4 Bend `check_operation` model are not updated here.
- Build environment: concurrent worktrees sharing `CARGO_TARGET_DIR` reuse each other's workspace artifacts (and the `xtask` binary, which embeds a checkout path), because Cargo records relative source paths there. Verification here touched sources before each run; CI or a run with no concurrent cargo should confirm.

### Windows verification checklist (`crates/app` was edited but not built)
- [ ] `cargo xtask check` on Windows (builds `app`; edited: `conflict.rs`, `conflict_view.rs`, `rebase_view.rs`, `repo_view.rs`, `notice.rs`; `ui` unchanged).
- [ ] Open an interactive rebase draft, make an outside `git merge` conflict, Abort in the conflict view: the merge is aborted on the first click.
- [ ] Rebase editor Cancel closes the draft and leaves any outside operation alone; "Abort rebase" on the running view still cancels or aborts at the next pause; Abort on a paused rebase still aborts it.
- [ ] With the conflict view on branch `a`'s rebase, switch to a rebase of `b` outside and click Skip before the refresh: refused ("moved on"), `b` untouched.
- [ ] `git rebase -x false <base>` outside, stage a change: Continue is disabled on the rebase page and the banner, the rebase page explains why; unstage and discard it: Continue is enabled again.
