# P18 - Exact index undo (git add -N) & UndoEntry codec validation (bug)
Status: review
Depends on: F2, P15a
Parallel-safe with: P13, P14, P16, P17, P19, P20, F3

## Goal
Fix F1 findings `D1` and `D5` (Law 8, `R03`): preserve intent-to-add (`git add -N`) and special index flags when undoing `IndexEffect::Rewrites` operations, and validate `UndoEntry` invariants in `undo_codec::decode`.

## Tasks
- [x] Fix `crates/shell/src/undo.rs` (`try_snapshot` / `replay_outcome`, `:140`, `:329`) so undoing commits, hunk stages, and other `IndexEffect::Rewrites` operations preserves intent-to-add (`git add -N`), skip-worktree, and assume-unchanged index entries (e.g. byte restore or explicit refusal when a tree cannot represent the index) (`D1`).
- [x] Enforce `UndoEntry` well-formedness in `crates/core/src/undo_codec.rs::decode` (`:248`, `:267`): `after_refs` names match `point.refs` in order, `Reversal::Never` / `StashKept` ⇔ `Reversible::No`, and `IndexEffect::RestoreBytes` ⇒ no refs/head restore (`D5`).
- [x] Guard `crates/core/src/undo.rs:268` against mismatched `refs`/`after_refs` lengths rather than silently dropping extras via `zip` (`D5`).
- [x] Add regression tests reproducing `D1` and `D5` (proven to fail without the fix).

## Definition of Done
- Regression tests for `D1` and `D5` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.

## Out of scope
`index.skipHash` soundness (`P15a`, prerequisite). `git status` refresh false-refusal trade-off (`D4` / `R16`). Bend proofs & conformance (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R03`). Ordered after `P15a` because both touch index identity / undo index handling.
- **2026-12-03 (implemented by Claude Opus 5.5 → `review`):**
  - `08aa56d` (core, `D5` + `D1` groundwork): `UndoEntry::well_formed` (`crates/core/src/undo.rs`): `after_refs` names = `point.refs` names in order; `reversible == point.reverse.reversible()` (new `Reversal::reversible`, now also used by `settle_undo`); `RestoreBytes` ⇒ no refs and `after_head == point.head`. `undo_codec::decode` calls it. `undo::plan` refuses a ref-list mismatch as `Changed(UndoMoved::Ref(<first mismatched name>))` before any other check, and refuses a `RestoreBytes` entry whose `HEAD` moved as `Changed(Head)` (the shell's bytes restore never moves `HEAD`). New `IndexEffect::RewritesTree` (legacy only, never planned by core).
  - `83626dd` (shell, `D1`): `try_snapshot` saves `Rewrites` like `RestoreBytes` (index bytes, `index-time`, shared index, `staged` tree; under `IndexLock`); stash-keep / discard saves now run after either snapshot kind. `replay_outcome` for `Rewrites`: reads the saved bytes first, holds `IndexLock` from the expect check across the ref transaction when `HEAD` stays, otherwise takes it after `git switch` against the current index; installs via `IndexLock::replace`; on failure rolls back refs and (new) `HEAD`. `RewritesTree` replays with `read-tree`, refused with `ErrorClass::Expected` while the index holds an intent-to-add / skip-worktree / assume-unchanged entry.
  - **Format / compatibility:** still `u1`. `Rewrites` now encodes as `rewrites-bytes`; the old word `rewrites` decodes as `RewritesTree` (pre-P18 rows keep their tree meaning and still undo when no special entries exist). An older app build drops `rewrites-bytes` rows (one undo less, never a misread). Stored rows that are not well formed are now dropped at load (`store.rs` counts them as skipped).
  - Regression tests (all fail with the fix reverted, pass with it): core `undo_codec::tests::{a_malformed_entry_is_refused, only_well_formed_entries_read_back, a_line_from_before_p18_keeps_its_tree_snapshot}`, `crates/core/tests/undo_props.rs::{a_recorded_ref_without_its_after_value_refuses_the_undo, an_index_bytes_restore_never_plans_a_head_move}`; shell `tests/undo.rs::{undo_commit_keeps_intent_to_add_and_skip_worktree_entries, a_tree_undo_point_from_before_p18_never_drops_special_entries}`, `tests/staging.rs::hunk_stage_undo_keeps_intent_to_add_and_skip_worktree_entries`, `tests/branches.rs::switch_undo_keeps_intent_to_add_and_skip_worktree_entries`. Planted reverts: old `shell/src/undo.rs` → the 4 shell tests fail; decode without `well_formed` → 2 codec tests fail; `plan` without the guards → 2 `undo_props` tests fail. (The codec legacy test is a format test, not a regression.)
  - Verified on the branch (headless Linux): `cargo fmt --all -- --check`, `cargo clippy -p invoke-core -p shell -p harness --tests -- -D warnings`, `cargo test -p invoke-core -p shell`, and `cargo xtask check --core` (963 passed, 0 failed) all pass.
  - Existing tests adjusted: `undo_codec` fixture now has matching `after_refs`; `snapshot_keeps_a_tree_alive_without_touching_the_index` uses `Untouched` (the tree path); `replay_refuses_when_a_ref_is_not_where_planned` replays a real `Rewrites` byte snapshot.
  - **Windows verification checklist:** `cargo test -p shell --test undo --test staging --test branches` on Windows (index byte install via `IndexLock::replace` after `git switch`; `update-index --skip-worktree` / `add -N` fixtures); measure commit snapshot latency (expected +~20–40 ms from `hash-object` + `mktree`, see DECISIONS).
  - **Out of scope, observed:** after an undo the restored pre-op index carries old stat data; a later `git status` may rewrite it (racy-git smudge / refresh), which is the `D4` refresh trade-off (unchanged). Shared `CARGO_TARGET_DIR` across worktrees reuses another worktree's `invoke-core` artifacts (workspace-relative metadata hash); touch sources before testing.
