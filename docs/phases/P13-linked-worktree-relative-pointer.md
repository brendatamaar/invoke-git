# P13 - Linked worktree with a relative gitdir pointer (bug)
Status: review
Depends on: F0
Parallel-safe with: P14, F1, F3, P15a, P15b, P16, P17, P18, P19, P20

## Goal
`linked_worktree_with_relative_git_file_pointer_is_discovered_independently` (`crates/shell/tests/advanced_repos.rs`) passes on Linux without changing the test.

## Tasks
- [x] Confirm the root cause before fixing. Suspected, not verified: `clean_absolute` in `crates/shell/src/advanced.rs` uses `std::path::absolute`, which resolves `..` on Windows but keeps it on Linux/macOS. A relative `gitdir` pointer (for example from `worktree.useRelativePaths` in git ≥ 2.48) then gives a path with `..` that never equals the workdir when compared through `same_worktree_path`, so `is_current` stays false.
- [x] Write a test that fails without the fix (or show that the existing test is that test, failing before and passing after).
- [x] Fix the path handling in `crates/shell/src/advanced.rs`.
- [x] Check that the worktree path shown to the user never contains `..`.
- [x] Check the target matching in `check_worktree_remove_target` with the same kind of path.
- [x] Check whether the test has failed on Linux CI since it was added (`4b9eccf`, P10, 2026-11-24). If CI is green, explain the difference (git version on the runner, how the fixture writes the pointer, temp dir layout) in Handoff notes.

## Definition of Done
- `cargo test -p shell --test advanced_repos linked_worktree_with_relative_git_file_pointer_is_discovered_independently` passes on Linux, with the test unchanged.
- `cargo xtask check --core` passes (together with P14).
- A test that fails without the fix is shown to fail once (planted revert of the fix).

## Out of scope
Other worktree, submodule or LFS behaviour (P10). Formal verification work (F1–F6).

## Handoff notes
- Found during F0 (`docs/phases/F0-verification-foundation.md`): the test fails the same way at `c81c05e`, before F0, on this VPS (git 2.43.0).
- **2026-12-03 (fixed → `review`):**
  - Root cause confirmed: `std::path::absolute` preserves `..` components on Unix, leaving relative `gitdir` pointers (e.g. `../../../wt-nested/.git`) with `..` in `wt_root`, so `same_worktree_path` returned `false` (`is_current` failed at `advanced_repos.rs:190`).
  - Fix in `crates/shell/src/advanced.rs`: `clean_absolute` now lexically normalizes `.` and `..` components via `normalize_components` (preserving missing/prunable paths without requiring `fs::canonicalize`), and `check_worktree_remove_target` also cleans `target_path` before comparing with `same_worktree_path`.
  - Added regression test `relative_gitdir_pointer_displays_no_dotdot_and_matches_remove_guard` verifying no `..` appears in displayed worktree paths and `check_worktree_remove_target` matches relative-pointer worktrees (even on git 2.43 which predates `worktree.useRelativePaths`); original test `linked_worktree_with_relative_git_file_pointer_is_discovered_independently` left unchanged (observed failing before fix, passes after).
  - CI history (`gh run list`/`gh run view`): `Core (ubuntu-latest)` was NOT green — it has been failing on pushes since P10/P11 (including runs `46678359666`, `46817801274`, `46845070118`, `46862837420`).
