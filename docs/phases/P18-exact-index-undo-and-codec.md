# P18 - Exact index undo (git add -N) & UndoEntry codec validation (bug)
Status: todo
Depends on: F2, P15a
Parallel-safe with: P13, P14, P16, P17, P19, P20, F3

## Goal
Fix F1 findings `D1` and `D5` (Law 8, `R03`): preserve intent-to-add (`git add -N`) and special index flags when undoing `IndexEffect::Rewrites` operations, and validate `UndoEntry` invariants in `undo_codec::decode`.

## Tasks
- [ ] Fix `crates/shell/src/undo.rs` (`try_snapshot` / `replay_outcome`, `:140`, `:329`) so undoing commits, hunk stages, and other `IndexEffect::Rewrites` operations preserves intent-to-add (`git add -N`), skip-worktree, and assume-unchanged index entries (e.g. byte restore or explicit refusal when a tree cannot represent the index) (`D1`).
- [ ] Enforce `UndoEntry` well-formedness in `crates/core/src/undo_codec.rs::decode` (`:248`, `:267`): `after_refs` names match `point.refs` in order, `Reversal::Never` / `StashKept` ⇔ `Reversible::No`, and `IndexEffect::RestoreBytes` ⇒ no refs/head restore (`D5`).
- [ ] Guard `crates/core/src/undo.rs:268` against mismatched `refs`/`after_refs` lengths rather than silently dropping extras via `zip` (`D5`).
- [ ] Add regression tests reproducing `D1` and `D5` (proven to fail without the fix).

## Definition of Done
- Regression tests for `D1` and `D5` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.

## Out of scope
`index.skipHash` soundness (`P15a`, prerequisite). `git status` refresh false-refusal trade-off (`D4` / `R16`). Bend proofs & conformance (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R03`). Ordered after `P15a` because both touch index identity / undo index handling.
