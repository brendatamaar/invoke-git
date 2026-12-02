# P17 - Conflict/rebase origin, AbortRequested split & pause: Other gate (bug)
Status: todo
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P16, P18, P19, P20, F3

## Goal
Fix F1 findings `B-R1`, `B-R2`, and `R22`: carry operation origin in `conflict::Operation` so `Continue`/`Skip`/`Abort` never run on another branch's rebase (Law 9), separate rebase-draft close from conflict-view `Abort`, and prevent `ContinueGate::Ready` from offering a failing Continue on `pause: Other` with staged changes.

## Tasks
- [ ] Extend `conflict::Operation` (`crates/core/src/conflict.rs:21`), `check_operation` (`:294`), `request_conflict` (`crates/core/src/step.rs:1632`), and `rebase::check` (`crates/shell/src/rebase.rs:123`) to carry and verify the paused operation's origin (branch + orig-head) (`B-R1`, `R05`).
- [ ] Split `Event::AbortRequested` (`crates/core/src/step.rs:147-148`) into distinct events for closing the interactive rebase draft (`crates/app/src/rebase_view.rs`) vs aborting a paused repo operation (`crates/app/src/conflict_view.rs:467`) so an open draft never swallows a conflict-view Abort (`B-R2`, `R21`).
- [ ] Update the continue gate for `pause: Other` (`R22`, Area B Missed #6) so `Continue` is not offered as ready when git would refuse it due to unexpected staged state.
- [ ] Add regression tests reproducing `B-R1`, `B-R2`, and `R22` (proven to fail without the fix).

## Definition of Done
- Regression tests for `B-R1`, `B-R2`, and `R22` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.
- Windows UI verification checklist recorded in Handoff notes (since `crates/app` event wiring is not built on headless Linux).

## Out of scope
Cancel safety (`P16`). Bend proof of `check_operation` (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R05`, `R21`, `R22`).
