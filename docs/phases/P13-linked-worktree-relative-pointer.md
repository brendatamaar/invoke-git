# P13 - Linked worktree with a relative gitdir pointer (bug)
Status: todo
Depends on: F0
Parallel-safe with: P14, F1, F3, P15a, P15b, P16, P17, P18, P19, P20

## Goal
`linked_worktree_with_relative_git_file_pointer_is_discovered_independently` (`crates/shell/tests/advanced_repos.rs`) passes on Linux without changing the test.

## Tasks
- [ ] Confirm the root cause before fixing. Suspected, not verified: `clean_absolute` in `crates/shell/src/advanced.rs` uses `std::path::absolute`, which resolves `..` on Windows but keeps it on Linux/macOS. A relative `gitdir` pointer (for example from `worktree.useRelativePaths` in git ≥ 2.48) then gives a path with `..` that never equals the workdir when compared through `same_worktree_path`, so `is_current` stays false.
- [ ] Write a test that fails without the fix (or show that the existing test is that test, failing before and passing after).
- [ ] Fix the path handling in `crates/shell/src/advanced.rs`.
- [ ] Check that the worktree path shown to the user never contains `..`.
- [ ] Check the target matching in `check_worktree_remove_target` with the same kind of path.
- [ ] Check whether the test has failed on Linux CI since it was added (`4b9eccf`, P10, 2026-11-24). If CI is green, explain the difference (git version on the runner, how the fixture writes the pointer, temp dir layout) in Handoff notes.

## Definition of Done
- `cargo test -p shell --test advanced_repos linked_worktree_with_relative_git_file_pointer_is_discovered_independently` passes on Linux, with the test unchanged.
- `cargo xtask check --core` passes (together with P14).
- A test that fails without the fix is shown to fail once (planted revert of the fix).

## Out of scope
Other worktree, submodule or LFS behaviour (P10). Formal verification work (F1–F6).

## Handoff notes
- Found during F0 (`docs/phases/F0-verification-foundation.md`): the test fails the same way at `c81c05e`, before F0, on this VPS (git 2.43.0).
