# P16 - Cancel safety & undo retention (bug)
Status: todo
Depends on: F2
Parallel-safe with: P13, P14, P15a, P15b, P17, P18, P19, P20, F3

## Goal
Fix F1 findings `B-C1`, `B-C2`, and `B-C4` per F2 decisions (`R04`, `R10`, `R11`): never kill non-atomic local-mutation requests such as `Pull` (`Merge` / `Rebase`), and when a cancelled operation already completed on disk, report `Succeeded` and keep its undo point.

## Tasks
- [ ] Enforce the static non-killable rule (`R10`) in `crates/core/src/step.rs::cancel` and `crates/shell/src/rebase.rs::is_sequencer` so `GitArgs::Pull` (fast-forward and `--rebase`) cannot be killed mid-local-mutation (`B-C1`, `B-C4`).
- [ ] Update cancel outcome and `finish_undo` (`crates/shell/src/runner.rs:635`, `crates/core/src/step.rs:797-817`) per F2 decision (`R04`, `R11`): if disk changed (e.g., commit already published before kill landed), report `Succeeded` and retain the undo point (`B-C2`).
- [ ] Add regression tests reproducing `B-C1`, `B-C2`, and `B-C4` (proven to fail without the fix).
- [ ] Put Windows verification checklist in Handoff notes for `B-C1`, `B-C2`, and `B-C5` (leftover locks after Windows job-object termination).

## Definition of Done
- Regression tests for `B-C1`, `B-C2`, and `B-C4` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.

## Out of scope
Phase-split pull (killing fetch half only before merge/rebase starts) unless chosen cleanly within scope; Windows leftover-lock cleanup (`B-C5`, pending Windows verification); Bend proof of `may_kill` / `finish_undo` (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R04`, `R10`, `R11`; `docs/DECISIONS.md` 2026-12-02 Law 13 clarification).
