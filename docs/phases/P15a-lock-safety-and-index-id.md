# P15a - Stale-lock safety, IndexLock::replace & index.skipHash (bug)
Status: todo
Depends on: F2
Parallel-safe with: P13, P14, P16, P17, P19, P20, F3

## Goal
Fix F1 findings `A6`, `A7`, and `D3`: stale-lock removal never deletes a live process's lock, `RemoveStaleLock` is serialized against writes and `IndexLock::replace` verifies lock identity before renaming, and `index_id` detects real index content changes even under `index.skipHash=true`.

## Tasks
- [ ] Require a fresh snapshot in `remove_stale_lock` (`crates/core/src/step.rs:448-455`) and serialize `RemoveStaleLock` against queued/running writes so a delayed removal task can never run while a write holds `index.lock` (`A6`, `A7`).
- [ ] Align `lock_to_offer` (`crates/app/src/sync.rs:208`) with `docs/spec/core-design.md` stale-lock policy (or record any updated policy in `docs/DECISIONS.md`).
- [ ] Verify lock file identity before renaming in `IndexLock::replace` (`crates/shell/src/precondition.rs:226-240`) so a foreign `index.lock` can never be renamed over `.git/index` (`A7`).
- [ ] Fix `precondition::index_id` (`crates/shell/src/precondition.rs:120-131`) so zero-trailer (`index.skipHash=true`) indexes hash the file content rather than relying solely on `(size, mtime)` (`D3`, Bend lemma `R02`).
- [ ] Add regression tests reproducing `A6`, `A7` (Linux shell half), and `D3` (proven to fail without the fix).

## Definition of Done
- Regression tests for `A6`, `A7`, and `D3` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.
- Windows verification checklist recorded in Handoff notes for `A7` (open-file sharing/delete semantics) and `D3` (coarse mtime on FAT32/exFAT).

## Out of scope
Check-then-spawn guard window for `git commit` / hunk stage (`P15b`). Exact index undo for `git add -N` (`P18`). Formal Bend proofs (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R02`, `R13`). Prasyarat untuk `P15b` dan `P18`.
