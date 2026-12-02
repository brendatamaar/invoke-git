# P15b - Check-then-spawn guard gap, collision classification & hunk stale-diff (bug)
Status: todo
Depends on: F2, P15a
Parallel-safe with: P13, P14, P16, P17, P19, P20, F3

## Goal
Fix F1 findings `A1`, `A2`, `A4`, `A5`, and `B-R3`: close or bound the check-then-spawn window on hunk staging and commit, classify outside apply collisions as `PreconditionChanged` rather than `ErrorClass::Bug`, and prevent false `StaleDiff` refusals on rapid user hunk staging.

## Tasks
- [ ] Decide and document commit locking design before coding: closing `A2` completely for `git commit` requires either plumbing (`write-tree`/`commit-tree` + `update-ref <old>` under `IndexLock`) or explicitly bounding what `CommitRequested` pins (`based_on` + re-check); record the design choice in `docs/DECISIONS.md`.
- [ ] Close the check-then-spawn window in `crates/shell/src/staging.rs` (`apply_outcome`: private index + `IndexLock`, matching `write_paths`) so hunk staging cannot apply onto a moved index (`A1`).
- [ ] Re-check `index_id` after a failed `git apply` in `crates/shell/src/staging.rs:297` so outside collisions map to `ErrorClass::PreconditionChanged` instead of `ErrorClass::Bug` (`A5`), and narrow non-collision `write_paths` failures (`staging.rs:74, 191`) so unrelated errors do not trigger collision retries.
- [ ] Address false `StaleDiff` on rapid consecutive hunk staging or staging during our own commit (`A4`: gate hunk clicks on `settled` in `crates/app` or distinguish our own index writes).
- [ ] Add regression tests reproducing `A1`, `A2`, `A4`, and `A5` (proven to fail without the fix).

## Definition of Done
- Regression tests for `A1`, `A2`, `A4`, and `A5` fail without the fix and pass with it (`cargo test -p invoke-core -p shell -p harness`).
- `cargo xtask check --core` passes.
- Updated `specs/quint/explore/a-queue/queue_guard.qnt` maintenance status recorded.

## Out of scope
Stale-lock removal and `index.skipHash` (`P15a`). Whole-file retry trade-off `A3`/`D2` (`docs/DECISIONS.md` 2026-12-01). Trace validation in CI (`F5`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R12`, `R15`, `R17`).
- Design decision required at phase start for `A2` (`git commit` takes `index.lock` itself; plumbing redesign vs bounded guard).
