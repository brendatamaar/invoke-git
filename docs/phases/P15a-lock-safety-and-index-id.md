# P15a - Stale-lock safety, IndexLock::replace & index.skipHash (bug)
Status: review
Depends on: F2
Parallel-safe with: P13, P14, P16, P17, P19, P20, F3

## Goal
Fix F1 findings `A6`, `A7`, and `D3`: stale-lock removal never deletes a live process's lock, `RemoveStaleLock` is serialized against writes and `IndexLock::replace` verifies lock identity before renaming, and `index_id` detects real index content changes even under `index.skipHash=true`.

## Tasks
- [x] Require a fresh snapshot in `remove_stale_lock` (`crates/core/src/step.rs:448-455`) and serialize `RemoveStaleLock` against queued/running writes so a delayed removal task can never run while a write holds `index.lock` (`A6`, `A7`).
- [x] Align `lock_to_offer` (`crates/app/src/sync.rs:208`) with `docs/spec/core-design.md` stale-lock policy (or record any updated policy in `docs/DECISIONS.md`).
- [x] Verify lock file identity before renaming in `IndexLock::replace` (`crates/shell/src/precondition.rs:226-240`) so a foreign `index.lock` can never be renamed over `.git/index` (`A7`).
- [x] Fix `precondition::index_id` (`crates/shell/src/precondition.rs:120-131`) so zero-trailer (`index.skipHash=true`) indexes hash the file content rather than relying solely on `(size, mtime)` (`D3`, Bend lemma `R02`).
- [x] Add regression tests reproducing `A6`, `A7` (Linux shell half), and `D3` (proven to fail without the fix).

## Definition of Done
- Regression tests for `A6`, `A7`, and `D3` fail without the fix and pass with it (`cargo test -p invoke-core -p shell`).
- `cargo xtask check --core` passes.
- Windows verification checklist recorded in Handoff notes for `A7` (open-file sharing/delete semantics) and `D3` (coarse mtime on FAT32/exFAT).

## Out of scope
Check-then-spawn guard window for `git commit` / hunk stage (`P15b`). Exact index undo for `git add -N` (`P18`). Formal Bend proofs (`F4`).

## Handoff notes
- Registered during F2 (`specs/FINDINGS.md`, `specs/CLASSIFICATION.md`: `R02`, `R13`). Prasyarat untuk `P15b` dan `P18`.

### P15a handoff (2026-12-03)
- **Commits:** `a605be4` core serialization (A6/A7 core), `f8acb09` `index_id` content hash (D3), `e42b8f8` `IndexLock` identity (A7 shell), plus the docs commit.
- **A6 / A7 core:** `OpQueue::lock_removal: LockRemoval { Idle, Removing }` + new `Event::StaleLockRemoved` (shell's answer to `Command::RemoveStaleLock`, sent whatever the removal found). `remove_stale_lock` needs `fresh_disk()` showing `HeldByOther`, nothing running/queued and `Idle`; `dispatch` starts nothing while `Removing`; `StaleLockRemoved` → `Idle` + full read. App `session.rs` now sends `StaleLockRemoved` (was `DiskChanged`); harness drives the command the same way.
- **`lock_to_offer`:** now mirrors exactly the core's acceptance conditions (fresh snapshot, idle queue, no removal out). The `core-design.md` rule "only after a cancel and not newer than the kill" was replaced by an updated policy (`docs/DECISIONS.md` 2026-12-03; `core-design.md` stale-lock paragraph updated): it needs lock age and kill time the state does not carry and would not help leftovers of crashed outside git. **Needs user approval** as a policy change; residual risk (user confirms removal of an old *live* lock, e.g. `git commit` waiting in an editor) is covered only by the confirm banner. `<ref>.lock` leftovers (B-C5) remain unhandled.
- **A7 shell:** `IndexLock::replace` and `Drop` check the path still names our file (Unix `(dev, ino)` of held fd vs `symlink_metadata`, fd held across rename). Windows: lock created without `FILE_SHARE_DELETE`; closed file compared (size, write time, creation time) just before rename. Mismatch → lock given up untouched, `PreconditionChanged` (staging maps it directly; a whole-file stage then retries once per DECISIONS 2026-12-01; undo reports `restore index: …` with that class). `replace` now returns `Result<(), Failure>`.
- **D3:** zero trailer → SHA-1 (`gix::hash`, no new crate) of the bytes before the trailer, zero-padded to the hash width. Cost: one full-index hash per read/guard, only for `skipHash` repos (big `feature.manyFiles` indexes; sha1dc is not the fastest) — no bench covers it; consider a bench in a later phase if it shows.
- **Regression tests (each proven to fail with a planted revert, pass with the fix):** core `a_second_removal_while_the_read_is_pending_is_refused` (A6/R5), `a_pending_lock_removal_holds_back_writes` (A7 core), updated property `a_lock_is_removed_only_when_it_cannot_be_ours`, new property `no_write_starts_while_a_lock_removal_is_out`; shell `precondition::lock_tests::a_foreign_lock_is_never_renamed_over_the_index` (A7/R6, Unix), `our_own_lock_is_installed_over_the_index`; `read_state::skip_hash_ids_depend_on_the_content` (replaces `…_depend_on_both_size_and_mtime`) and `skip_hash_guard_sees_a_same_size_restage_within_one_tick` (D3, real git, mtime stand-in).
- **Verification run on the VPS:** `cargo fmt --all -- --check` ok; `cargo clippy -p invoke-core -p shell -p harness --tests -- -D warnings` ok; `cargo test -p invoke-core` all pass; shell: lib `lock_tests` and `read_state` skip-hash tests pass. The full `cargo test -p shell` run and `cargo xtask check --core` were **not completed**: the VPS disk filled (0 bytes free; shared `target/` is ~20 GB, ~11 GB of it stale per-worktree `debug/build/shell/*` dirs). Re-run both once space is freed — staging/undo/discard suites exercise `IndexLock::replace`.
- **Windows cfg check:** full `cargo check --target x86_64-pc-windows-msvc -p shell` cannot run here (bundled sqlite needs MSVC). The exact `IndexLock`/`create_lock_file`/`same_file` source was checked and clippy'd (`-D warnings`) for `x86_64-pc-windows-msvc` in a std-only stub crate: clean.
- **Coverage maintenance:** `specs/quint/refresh_vs_user.qnt` (covers `OpQueue`, write queue, `precondition::check/acquire`) and `specs/bend/explore/d-decisions/*` (cover `index_id`) touch changed code; sync stays `unconfirmed` — Model 1 has no stale-lock removal, and the explore `queue_guard` (`userRemoveStaleLock`, `shellRemoveLock`, `shInstall`) and Bend `refute_g2/refute_u2` should be re-run against this fix in F4/F5 (not changed here; model changes are separate commits under change control).
- **Windows verification checklist:**
  - [ ] `cargo check -p app` / `cargo xtask check` build on Windows (app touched: `session.rs` sends `Event::StaleLockRemoved`, `sync.rs` `lock_to_offer` + its unit test; imports `Area`/`ChangeSet` dropped from `session.rs`).
  - [ ] `cargo test -p shell` on Windows, incl. `our_own_lock_is_installed_over_the_index` (rename after closing a `FILE_SHARE_DELETE`-less handle).
  - [ ] A7: while a stage holds `IndexLock`, `shell::remove_index_lock` (and Explorer/`del`) must fail with a sharing violation and leave `index.lock`; after the write, the lock is gone and `.git/index` is valid (`git status` ok).
  - [ ] A7: Windows tunneling (delete + recreate `index.lock` within 15 s keeps creation time) can only matter in the instant between close and rename; confirm no regression in staging under an editor running `git status` in a loop.
  - [ ] UI: lock banner appears only after 2 s of a foreign lock on a fresh read; "Remove lock file" removes it once; a second click while it runs is refused/hidden; queued stages run only after the re-read.
  - [ ] D3: on a FAT32/exFAT USB stick with `git config index.skipHash true`, restage a file with same-size content within 2 s from a terminal; the app's next stage/undo must refuse ("The repo changed") instead of overwriting.
